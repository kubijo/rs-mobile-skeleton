package skeleton.shell.lab

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.uwb.RangingParameters
import androidx.core.uwb.RangingResult
import androidx.core.uwb.UwbAddress
import androidx.core.uwb.UwbClientSessionScope
import androidx.core.uwb.UwbComplexChannel
import androidx.core.uwb.UwbDevice
import androidx.core.uwb.UwbManager
import kotlin.coroutines.cancellation.CancellationException
import kotlin.random.Random
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import skeleton.core.Distance
import skeleton.core.FiraSession
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger
import skeleton.core.ReaderId
import skeleton.core.SessionId
import skeleton.core.ShortAddress

private const val FEATURE = "android.hardware.uwb"

/**
 * Measures the distance to readers, with a session for each. Runs on the main thread.
 *
 * None of this has run on a phone.
 */
internal class UwbRanger(private val context: Context, private val report: (LabEvent) -> Unit) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val sessions = mutableMapOf<ReaderId, UwbClientSessionScope>()
    private val jobs = mutableMapOf<ReaderId, Job>()

    /** A radio that is switched off counts as on here. Starting a session finds out. */
    fun radio(): Radio =
        when {
            !supported() -> Radio.UNSUPPORTED
            permissions().any {
                context.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED
            } -> Radio.UNAUTHORIZED
            else -> Radio.ON
        }

    fun permissions(): List<String> =
        if (supported()) listOf(Manifest.permission.UWB_RANGING) else emptyList()

    /** The phone gets its address with the session scope, and picks the session's identifier. */
    fun prepare(reader: ReaderId) {
        stop(reader)
        jobs[reader] = scope.launch {
            guarded(reader) {
                val session = UwbManager.createInstance(context).controleeSessionScope()
                sessions[reader] = session
                val id = SessionId(Random.nextInt(1, Int.MAX_VALUE).toUInt())
                val ranger = Ranger.Fira(ShortAddress(session.localAddress.address), id)
                report(LabEvent.RangingPrepared(reader, ranger))
            }
        }
    }

    fun start(reader: ReaderId, offered: FiraSession) {
        val session = sessions[reader] ?: return
        val parameters =
            RangingParameters(
                uwbConfigType = RangingParameters.CONFIG_UNICAST_DS_TWR,
                sessionId = offered.id.number.toInt(),
                subSessionId = 0,
                sessionKeyInfo = offered.key.bytes,
                subSessionKeyInfo = null,
                complexChannel =
                    UwbComplexChannel(
                        channel = offered.channel.number.toInt(),
                        preambleIndex = offered.preamble.index.toInt(),
                    ),
                peerDevices = listOf(UwbDevice(UwbAddress(offered.peer.bytes))),
                updateRateType = RangingParameters.RANGING_UPDATE_RATE_FREQUENT,
            )
        jobs[reader] = scope.launch {
            guarded(reader) {
                session.prepareSession(parameters).collect { result ->
                    when (result) {
                        is RangingResult.RangingResultPosition ->
                            result.position.distance?.let { metres ->
                                report(LabEvent.Ranged(reader, Distance.metres(metres.value)))
                            }
                        is RangingResult.RangingResultPeerDisconnected ->
                            report(LabEvent.RangingEnded(reader, "the reader stopped answering"))
                        else -> Unit
                    }
                }
            }
        }
    }

    fun stop(reader: ReaderId) {
        jobs.remove(reader)?.cancel()
        sessions.remove(reader)
    }

    fun close() {
        scope.cancel()
        jobs.clear()
        sessions.clear()
    }

    private fun supported(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            context.packageManager.hasSystemFeature(FEATURE)

    /** The library throws several unrelated types, and each means the end of ranging. */
    @Suppress("TooGenericExceptionCaught")
    private suspend fun guarded(reader: ReaderId, step: suspend () -> Unit) {
        try {
            step()
        } catch (stopped: CancellationException) {
            throw stopped
        } catch (failure: Exception) {
            report(LabEvent.RangingEnded(reader, failure.message ?: failure.toString()))
        }
    }
}
