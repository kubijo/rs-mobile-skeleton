package skeleton.shell.lab

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattConnectionSettings
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothProfile
import android.content.Context
import android.os.Build
import android.os.Handler
import java.util.UUID
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.uuid.toJavaUuid
import skeleton.core.LabEvent
import skeleton.core.LabIdentifiers
import skeleton.core.ReaderId
import skeleton.core.SignalStrength
import skeleton.ui.RequestQueue

/** A reader answers within a few connection intervals, which is well under a second. */
private val ANSWER_WITHIN = 5.seconds

/** How long hanging up waits for the reader to take the goodbye. */
private val GOODBYE_WITHIN = 1.seconds

/**
 * One connection to one reader.
 *
 * It asks for verdicts first, because a reader may challenge as soon as it is asked for challenges.
 */
@SuppressLint("MissingPermission")
internal class GattLink(
    val reader: ReaderId,
    identifiers: LabIdentifiers,
    private val main: Handler,
    private val relay: (GattLink, LabEvent) -> Unit,
) : BluetoothGattCallback() {
    private val report: (LabEvent) -> Unit = { relay(this, it) }
    private val service = identifiers.service.toJavaUuid()
    private val challenge = identifiers.challenge.toJavaUuid()
    private val response = identifiers.response.toJavaUuid()
    private val verdict = identifiers.verdict.toJavaUuid()
    private val signal = identifiers.signal.toJavaUuid()
    private val rangingService = identifiers.rangingService.toJavaUuid()
    private val rangingWrite = identifiers.rangingWrite.toJavaUuid()
    private val rangingNotify = identifiers.rangingNotify.toJavaUuid()

    private val queue =
        RequestQueue(ANSWER_WITHIN) { delay, action ->
            main.postDelayed(action, delay.inWholeMilliseconds)
        }
    private var gatt: BluetoothGatt? = null
    private var ready = false
    private var leaving = false
    private val giveUp = Runnable { gatt?.let { fail(it, "no answer") } }

    private var rssiWaiting = false

    /** Has the callbacks arrive on the main thread, as the [RequestQueue] has no lock. */
    fun open(context: Context, device: BluetoothDevice, within: Duration) {
        main.postDelayed(giveUp, within.inWholeMilliseconds)
        gatt =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.CINNAMON_BUN) {
                val settings =
                    BluetoothGattConnectionSettings.Builder()
                        .setTransport(BluetoothDevice.TRANSPORT_LE)
                        .setAutoConnectEnabled(false)
                        .build()
                device.connectGatt(settings, context.mainExecutor, this)
            } else {
                @Suppress("DEPRECATION")
                device.connectGatt(
                    context,
                    false,
                    this,
                    BluetoothDevice.TRANSPORT_LE,
                    BluetoothDevice.PHY_LE_1M_MASK,
                    main,
                )
            }
    }

    /**
     * Android does not say when it has cancelled an attempt to connect, so that is reported here.
     * With [atOnce] it does not wait for Android to report the end of a connection either. After
     * Bluetooth was switched off that may never come, and the connection's resources would leak.
     */
    fun close(atOnce: Boolean = false) {
        val gatt = gatt ?: return
        when {
            !ready || atOnce -> fail(gatt, "cancelled")
            !leaving -> leave(gatt)
        }
    }

    /**
     * Has the reader close the connection, by asking for no more challenges.
     *
     * Android may say that it has closed it and still keep it open: a tablet on Android 17 logged
     * "start link idle timer for 4 seconds".
     *
     * Until then, a reader that serves one phone at a time is lost to everyone else.
     */
    private fun leave(gatt: BluetoothGatt) {
        leaving = true
        queue.add {
            val asked = gatt.requestNotifications(service, challenge, on = false)
            if (!asked) gatt.disconnect()
            asked
        }
        main.postDelayed({ this.gatt?.disconnect() }, GOODBYE_WITHIN.inWholeMilliseconds)
    }

    fun readRssi() {
        if (!ready || rssiWaiting) return
        rssiWaiting = true
        queue.add {
            rssiWaiting = false
            gatt?.readRemoteRssi() == true
        }
    }

    fun respond(bytes: ByteArray) = write(service, response, bytes)

    /** Does nothing with a reader that has no such characteristic. */
    fun tellSignal(bytes: ByteArray) = write(service, signal, bytes)

    fun range(bytes: ByteArray) = write(rangingService, rangingWrite, bytes)

    private fun write(service: UUID, characteristic: UUID, bytes: ByteArray) {
        queue.add { gatt?.request(service, characteristic, bytes) == true }
    }

    override fun onCharacteristicWrite(
        gatt: BluetoothGatt,
        characteristic: BluetoothGattCharacteristic,
        status: Int,
    ) {
        queue.answered()
    }

    override fun onConnectionStateChange(gatt: BluetoothGatt, status: Int, newState: Int) {
        main.removeCallbacks(giveUp)
        when (newState) {
            BluetoothProfile.STATE_CONNECTED -> gatt.discoverServices()
            BluetoothProfile.STATE_DISCONNECTED -> {
                queue.clear()
                gatt.close()
                this.gatt = null
                report(
                    if (ready) {
                        LabEvent.ReaderDropped(reader)
                    } else {
                        LabEvent.ConnectFailed(reader, "status $status")
                    }
                )
                ready = false
            }
        }
    }

    override fun onServicesDiscovered(gatt: BluetoothGatt, status: Int) {
        if (gatt.getService(service) == null) {
            fail(gatt, "the reader does not offer the lab's service")
        } else {
            subscribe(gatt, service, verdict, "could not ask for verdicts")
        }
    }

    override fun onDescriptorWrite(
        gatt: BluetoothGatt,
        descriptor: BluetoothGattDescriptor,
        status: Int,
    ) {
        queue.answered()
        if (leaving && descriptor.characteristic.uuid == challenge) {
            gatt.disconnect()
            return
        }
        val granted = status == BluetoothGatt.GATT_SUCCESS
        when (descriptor.characteristic.uuid) {
            // Ranging is an extra, so a refusal is no failure.
            rangingNotify -> if (granted) report(LabEvent.RangingAvailable(reader))
            verdict ->
                if (!granted) {
                    fail(gatt, "notifications refused: $status")
                } else {
                    subscribe(gatt, service, challenge, "could not ask for challenges")
                }

            else ->
                if (!granted) {
                    fail(gatt, "notifications refused: $status")
                } else {
                    ready = true
                    report(LabEvent.ReaderConnected(reader))
                    // Most readers have no such service.
                    subscribe(gatt, rangingService, rangingNotify, null)
                }
        }
    }

    @Deprecated("Android 13 replaced this with the overload that carries the value.")
    override fun onCharacteristicChanged(
        gatt: BluetoothGatt,
        characteristic: BluetoothGattCharacteristic,
    ) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            @Suppress("DEPRECATION")
            onCharacteristicChanged(gatt, characteristic, characteristic.value ?: byteArrayOf())
        }
    }

    override fun onCharacteristicChanged(
        gatt: BluetoothGatt,
        characteristic: BluetoothGattCharacteristic,
        value: ByteArray,
    ) {
        when (characteristic.uuid) {
            challenge -> report(LabEvent.ChallengeReceived(reader, value))
            verdict -> report(LabEvent.VerdictReceived(reader, value))
            rangingNotify -> report(LabEvent.RangingReceived(reader, value))
        }
    }

    override fun onReadRemoteRssi(gatt: BluetoothGatt, rssi: Int, status: Int) {
        queue.answered()
        val strength = SignalStrength.reported(rssi)
        if (status == BluetoothGatt.GATT_SUCCESS && strength != null) {
            report(LabEvent.RssiRead(reader, strength))
        }
    }

    /** If the request cannot even be made, the connection fails for the reason [orFail] gives. */
    private fun subscribe(
        gatt: BluetoothGatt,
        service: UUID,
        characteristic: UUID,
        orFail: String?,
    ) {
        queue.add {
            val asked = gatt.requestNotifications(service, characteristic)
            if (!asked && orFail != null) fail(gatt, orFail)
            asked
        }
    }

    private fun fail(gatt: BluetoothGatt, reason: String) {
        report(LabEvent.ConnectFailed(reader, reason))
        main.removeCallbacks(giveUp)
        queue.clear()
        ready = false
        this.gatt = null
        gatt.disconnect()
        gatt.close()
    }
}
