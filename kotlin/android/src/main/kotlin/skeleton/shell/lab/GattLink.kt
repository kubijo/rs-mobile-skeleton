package skeleton.shell.lab

import android.annotation.SuppressLint
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothProfile
import android.os.Build
import java.util.UUID
import skeleton.core.LabEvent
import skeleton.core.LabIdentifiers

/**
 * The descriptor every notifying characteristic has, by which a client switches notifications on.
 */
private val CLIENT_CONFIGURATION: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

/**
 * One connection to one reader.
 *
 * Once connected it finds the lab's service and asks to be notified of verdicts, then of
 * challenges: in that order, because a reader may challenge the moment it is asked for them. Only
 * then does it report the reader as connected. A reader that also has the ranging characteristic is
 * asked for its notifications last, and reported as able to range once it agrees.
 */
@SuppressLint("MissingPermission")
internal class GattLink(
    private val reader: String,
    identifiers: LabIdentifiers,
    private val report: (LabEvent) -> Unit,
) : BluetoothGattCallback() {
    private val service = UUID.fromString(identifiers.service)
    private val challenge = UUID.fromString(identifiers.challenge)
    private val response = UUID.fromString(identifiers.response)
    private val verdict = UUID.fromString(identifiers.verdict)
    private val ranging = UUID.fromString(identifiers.ranging)

    private var gatt: BluetoothGatt? = null
    private var ready = false

    fun open(gatt: BluetoothGatt?) {
        this.gatt = gatt
    }

    fun close() {
        gatt?.disconnect()
    }

    fun readRssi() {
        if (ready) gatt?.readRemoteRssi()
    }

    fun respond(bytes: ByteArray) = write(response, bytes)

    fun range(bytes: ByteArray) = write(ranging, bytes)

    private fun write(characteristic: UUID, bytes: ByteArray) {
        val gatt = gatt ?: return
        val target = gatt.getService(service)?.getCharacteristic(characteristic) ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            gatt.writeCharacteristic(
                target,
                bytes,
                BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT,
            )
        } else {
            @Suppress("DEPRECATION")
            target.value = bytes
            @Suppress("DEPRECATION") gatt.writeCharacteristic(target)
        }
    }

    override fun onConnectionStateChange(gatt: BluetoothGatt, status: Int, newState: Int) {
        when (newState) {
            BluetoothProfile.STATE_CONNECTED -> gatt.discoverServices()
            BluetoothProfile.STATE_DISCONNECTED -> {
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
        } else if (!subscribe(gatt, verdict)) {
            fail(gatt, "could not ask for verdicts")
        }
    }

    override fun onDescriptorWrite(
        gatt: BluetoothGatt,
        descriptor: BluetoothGattDescriptor,
        status: Int,
    ) {
        val granted = status == BluetoothGatt.GATT_SUCCESS
        when (descriptor.characteristic.uuid) {
            // Ranging is an extra: a reader that refuses it is still a reader.
            ranging -> if (granted) report(LabEvent.RangingAvailable(reader))
            verdict ->
                if (!granted) {
                    fail(gatt, "notifications refused: $status")
                } else if (!subscribe(gatt, challenge)) {
                    fail(gatt, "could not ask for challenges")
                }
            else ->
                if (!granted) {
                    fail(gatt, "notifications refused: $status")
                } else {
                    ready = true
                    report(LabEvent.ReaderConnected(reader))
                    // Nothing follows from this failing: most readers have no such radio.
                    subscribe(gatt, ranging)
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
            notified(characteristic.uuid, characteristic.value ?: byteArrayOf())
        }
    }

    override fun onCharacteristicChanged(
        gatt: BluetoothGatt,
        characteristic: BluetoothGattCharacteristic,
        value: ByteArray,
    ) {
        notified(characteristic.uuid, value)
    }

    override fun onReadRemoteRssi(gatt: BluetoothGatt, rssi: Int, status: Int) {
        if (status == BluetoothGatt.GATT_SUCCESS) {
            report(LabEvent.RssiRead(reader, rssi.toShort()))
        }
    }

    private fun notified(characteristic: UUID, value: ByteArray) {
        when (characteristic) {
            challenge -> report(LabEvent.ChallengeReceived(reader, value))
            verdict -> report(LabEvent.VerdictReceived(reader, value))
            ranging -> report(LabEvent.RangingReceived(reader, value))
        }
    }

    private fun subscribe(gatt: BluetoothGatt, characteristic: UUID): Boolean {
        val target = gatt.getService(service)?.getCharacteristic(characteristic)
        val descriptor = target?.getDescriptor(CLIENT_CONFIGURATION)
        if (
            target == null ||
                descriptor == null ||
                !gatt.setCharacteristicNotification(target, true)
        ) {
            return false
        }
        val enable = BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            gatt.writeDescriptor(descriptor, enable) ==
                android.bluetooth.BluetoothStatusCodes.SUCCESS
        } else {
            @Suppress("DEPRECATION")
            descriptor.value = enable
            @Suppress("DEPRECATION") gatt.writeDescriptor(descriptor)
        }
    }

    private fun fail(gatt: BluetoothGatt, reason: String) {
        report(LabEvent.ConnectFailed(reader, reason))
        ready = false
        this.gatt = null
        gatt.disconnect()
        gatt.close()
    }
}
