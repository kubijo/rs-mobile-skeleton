package skeleton.shell.lab

import android.annotation.SuppressLint
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothStatusCodes
import android.os.Build
import java.util.UUID

/** Bluetooth's own descriptor for switching a characteristic's notifications on. */
private val CLIENT_CONFIGURATION: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

/** Writes to a characteristic, and says whether the request went out. */
@SuppressLint("MissingPermission")
internal fun BluetoothGatt.request(service: UUID, characteristic: UUID, bytes: ByteArray): Boolean {
    val target = getService(service)?.getCharacteristic(characteristic)
    return when {
        target == null -> false
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
            writeCharacteristic(target, bytes, BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT) ==
                BluetoothStatusCodes.SUCCESS
        else -> {
            @Suppress("DEPRECATION")
            target.value = bytes
            @Suppress("DEPRECATION") writeCharacteristic(target)
        }
    }
}

/**
 * Asks to be notified on a characteristic, or no longer to be, and says whether the request went
 * out.
 */
@SuppressLint("MissingPermission")
internal fun BluetoothGatt.requestNotifications(
    service: UUID,
    characteristic: UUID,
    on: Boolean = true,
): Boolean {
    val target = getService(service)?.getCharacteristic(characteristic)
    val descriptor = target?.getDescriptor(CLIENT_CONFIGURATION)
    val value =
        if (on) {
            BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
        } else {
            BluetoothGattDescriptor.DISABLE_NOTIFICATION_VALUE
        }
    return when {
        target == null || descriptor == null -> false
        !setCharacteristicNotification(target, on) -> false
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
            writeDescriptor(descriptor, value) == BluetoothStatusCodes.SUCCESS
        else -> {
            @Suppress("DEPRECATION")
            descriptor.value = value
            @Suppress("DEPRECATION") writeDescriptor(descriptor)
        }
    }
}
