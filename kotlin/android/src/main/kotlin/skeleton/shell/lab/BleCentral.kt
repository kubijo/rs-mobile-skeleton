package skeleton.shell.lab

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import java.util.UUID
import skeleton.core.LabEvent
import skeleton.core.LabIdentifiers
import skeleton.core.Radio

private const val RSSI_EVERY_MS = 1000L

/**
 * The phone's Bluetooth side: it scans for readers and connects to them, as the core asks.
 *
 * Every report reaches [report] on the main thread, whatever thread Android called back on. Callers
 * hold the permissions [permissions] lists before calling anything but [radio].
 */
@SuppressLint("MissingPermission")
class BleCentral(
    private val context: Context,
    private val identifiers: LabIdentifiers,
    private val report: (LabEvent) -> Unit,
) {
    private val main = Handler(Looper.getMainLooper())
    private val adapter: BluetoothAdapter? =
        context.getSystemService(BluetoothManager::class.java)?.adapter
    private val links = mutableMapOf<String, GattLink>()
    private var scanning = false

    private val heard =
        object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) {
                val seen =
                    LabEvent.ReaderSeen(
                        reader = result.device.address,
                        name = result.scanRecord?.deviceName,
                        rssi = result.rssi.toShort(),
                    )
                main.post { report(seen) }
            }

            override fun onScanFailed(errorCode: Int) {
                main.post { report(LabEvent.BluetoothChanged(Radio.OFF)) }
            }
        }

    private val readRssi =
        object : Runnable {
            override fun run() {
                links.values.forEach(GattLink::readRssi)
                if (links.isNotEmpty()) main.postDelayed(this, RSSI_EVERY_MS)
            }
        }

    /** Whether Bluetooth can be used right now. */
    fun radio(): Radio =
        when {
            adapter == null -> Radio.UNSUPPORTED
            permissions().any {
                context.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED
            } -> Radio.UNAUTHORIZED
            adapter.isEnabled -> Radio.ON
            else -> Radio.OFF
        }

    fun startScan() {
        val scanner = adapter?.bluetoothLeScanner ?: return
        val filter =
            ScanFilter.Builder()
                .setServiceUuid(ParcelUuid(UUID.fromString(identifiers.service)))
                .build()
        val settings =
            ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        scanner.startScan(listOf(filter), settings, heard)
        scanning = true
    }

    fun stopScan() {
        if (!scanning) return
        scanning = false
        adapter?.bluetoothLeScanner?.stopScan(heard)
    }

    fun connect(reader: String) {
        val device = adapter?.getRemoteDevice(reader) ?: return
        val link = GattLink(reader, identifiers, ::relay)
        links[reader] = link
        link.open(device.connectGatt(context, false, link, BluetoothDevice.TRANSPORT_LE))
        main.removeCallbacks(readRssi)
        main.postDelayed(readRssi, RSSI_EVERY_MS)
    }

    fun disconnect(reader: String) {
        links[reader]?.close()
    }

    fun write(reader: String, bytes: ByteArray) {
        links[reader]?.respond(bytes)
    }

    fun writeRanging(reader: String, bytes: ByteArray) {
        links[reader]?.range(bytes)
    }

    /** Lets go of everything, when the screen that owns this goes away. */
    fun close() {
        stopScan()
        main.removeCallbacks(readRssi)
        links.values.toList().forEach(GattLink::close)
        links.clear()
    }

    private fun relay(event: LabEvent) {
        main.post {
            if (event is LabEvent.ReaderDropped || event is LabEvent.ConnectFailed) {
                links.remove(event.reader())
            }
            report(event)
        }
    }

    companion object {
        /** What the person must allow before the phone may scan and connect. */
        fun permissions(): List<String> =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT)
            } else {
                listOf(
                    Manifest.permission.ACCESS_COARSE_LOCATION,
                    Manifest.permission.ACCESS_FINE_LOCATION,
                )
            }
    }
}

private fun LabEvent.reader(): String? =
    when (this) {
        is LabEvent.ReaderDropped -> reader
        is LabEvent.ConnectFailed -> reader
        else -> null
    }
