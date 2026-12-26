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
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import skeleton.core.FiraSession
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger

/** The system feature a phone with an ultra-wideband radio declares. */
private const val FEATURE = "android.hardware.uwb"

private const val CENTIMETRES_PER_METRE = 100

/**
 * The phone's ultra-wideband radio, ranging with one reader at a time per session.
 *
 * The phone is the side that answers: the reader controls the session and says which channel and
 * key to use. Everything here runs on the main thread, and so does every report.
 *
 * None of this has run on a phone.
 */
internal class UwbRanger(private val context: Context, private val report: (LabEvent) -> Unit) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val sessions = mutableMapOf<String, UwbClientSessionScope>()
    private val jobs = mutableMapOf<String, Job>()

    /**
     * Whether the radio can be used. A radio the person has switched off still counts as on here:
     * finding that out means asking the radio's service, and starting a session says so anyway.
     */
    fun radio(): Radio =
        when {
            !supported() -> Radio.UNSUPPORTED
            permissions().any {
                context.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED
            } -> Radio.UNAUTHORIZED
            else -> Radio.ON
        }

    /** What the person must allow before the phone may range; nothing on a phone that cannot. */
    fun permissions(): List<String> =
        if (supported()) listOf(Manifest.permission.UWB_RANGING) else emptyList()

    /** Gets a session ready, which is what gives the phone the address it will answer on. */
    fun prepare(reader: String) {
        stop(reader)
        jobs[reader] = scope.launch {
            guarded(reader) {
                val session = UwbManager.createInstance(context).controleeSessionScope()
                sessions[reader] = session
                report(
                    LabEvent.RangingPrepared(reader, Ranger.Fira(session.localAddress.address))
                )
            }
        }
    }

    /** Joins the reader's session and reports each distance. */
    fun start(reader: String, offered: FiraSession) {
        val session = sessions[reader] ?: return
        val parameters =
            RangingParameters(
                uwbConfigType = RangingParameters.CONFIG_UNICAST_DS_TWR,
                sessionId = offered.id.toInt(),
                subSessionId = 0,
                sessionKeyInfo = offered.key,
                subSessionKeyInfo = null,
                complexChannel =
                    UwbComplexChannel(offered.channel.toInt(), offered.preamble.toInt()),
                peerDevices = listOf(UwbDevice(UwbAddress(offered.peer))),
                updateRateType = RangingParameters.RANGING_UPDATE_RATE_FREQUENT,
            )
        jobs[reader] = scope.launch {
            guarded(reader) {
                session.prepareSession(parameters).collect { result ->
                    when (result) {
                        is RangingResult.RangingResultPosition ->
                            result.position.distance?.let { distance ->
                                val centimetres =
                                    (distance.value * CENTIMETRES_PER_METRE).roundToInt()
                                report(
                                    LabEvent.Ranged(reader, centimetres.coerceAtLeast(0).toUInt())
                                )
                            }
                        is RangingResult.RangingResultPeerDisconnected ->
                            report(LabEvent.RangingEnded(reader, "the reader stopped answering"))
                        else -> Unit
                    }
                }
            }
        }
    }

    fun stop(reader: String) {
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

    /**
     * Runs one step and reports its failure as the end of ranging. The library, and the system
     * service behind it, fail with exceptions of several unrelated types, and every one of them
     * means the same thing here.
     */
    @Suppress("TooGenericExceptionCaught")
    private suspend fun guarded(reader: String, step: suspend () -> Unit) {
        try {
            step()
        } catch (stopped: CancellationException) {
            throw stopped
        } catch (failure: Exception) {
            report(LabEvent.RangingEnded(reader, failure.message ?: failure.toString()))
        }
    }
}
