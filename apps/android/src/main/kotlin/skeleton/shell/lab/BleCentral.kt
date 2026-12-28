package skeleton.shell.lab

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanRecord
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.uuid.toJavaUuid
import skeleton.core.LabEvent
import skeleton.core.LabIdentifiers
import skeleton.core.Radio
import skeleton.core.ReaderId
import skeleton.core.SignalStrength

private val RSSI_EVERY = 1.seconds

/**
 * Scans for readers and connects to them.
 *
 * Everything but [radio] needs the [permissions] to have been granted.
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
    private val links = mutableMapOf<ReaderId, GattLink>()
    private var scan: Scan? = null

    /** One for each scan, so that a late report from an earlier one can be told apart. */
    private inner class Scan : ScanCallback() {
        override fun onScanResult(callbackType: Int, result: ScanResult) {
            relay(
                LabEvent.ReaderSeen(
                    reader = ReaderId(result.device.address),
                    name = result.scanRecord?.deviceName,
                    manufacturer = result.scanRecord?.manufacturer(),
                    rssi = SignalStrength.reported(result.rssi) ?: return,
                )
            )
        }

        override fun onScanFailed(errorCode: Int) = relay(LabEvent.ScanFailed(reason(errorCode)))

        private fun relay(event: LabEvent) {
            main.post { if (scan === this) report(event) }
        }
    }

    private val readRssi =
        object : Runnable {
            override fun run() {
                links.values.forEach(GattLink::readRssi)
                if (links.isNotEmpty()) main.postDelayed(this, RSSI_EVERY.inWholeMilliseconds)
            }
        }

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
                .setServiceUuid(ParcelUuid(identifiers.service.toJavaUuid()))
                .build()
        val settings =
            ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        stopScan()
        scan = Scan().also { scanner.startScan(listOf(filter), settings, it) }
    }

    fun stopScan() {
        val stopped = scan ?: return
        scan = null
        adapter?.bluetoothLeScanner?.stopScan(stopped)
    }

    fun connect(reader: ReaderId, within: Duration) {
        val device = adapter?.getRemoteDevice(reader.text) ?: return
        links[reader]?.close(atOnce = true)
        val link = GattLink(reader, identifiers, main, ::relay)
        links[reader] = link
        link.open(context, device, within)
        main.removeCallbacks(readRssi)
        main.postDelayed(readRssi, RSSI_EVERY.inWholeMilliseconds)
    }

    fun disconnect(reader: ReaderId) {
        links[reader]?.close()
    }

    fun write(reader: ReaderId, bytes: ByteArray) {
        links[reader]?.respond(bytes)
    }

    fun writeSignal(reader: ReaderId, bytes: ByteArray) {
        links[reader]?.tellSignal(bytes)
    }

    fun writeRanging(reader: ReaderId, bytes: ByteArray) {
        links[reader]?.range(bytes)
    }

    fun close() {
        stopScan()
        main.removeCallbacks(readRssi)
        links.values.forEach { it.close(atOnce = true) }
        links.clear()
    }

    /**
     * A link left over from before Bluetooth was switched off can still report after another one to
     * the same reader has replaced it.
     *
     * That says nothing about the new one.
     */
    private fun relay(link: GattLink, event: LabEvent) {
        main.post {
            if (links[link.reader] === link) {
                if (event is LabEvent.ReaderDropped || event is LabEvent.ConnectFailed) {
                    links.remove(link.reader)
                }
                report(event)
            }
        }
    }

    companion object {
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

/**
 * The first manufacturer's data as it was advertised: Android files it under the company's
 * identifier, which goes back in front, least significant byte first.
 */
private fun ScanRecord.manufacturer(): ByteArray? {
    val filed = manufacturerSpecificData
    if (filed.size() == 0) return null
    val company = filed.keyAt(0)
    return byteArrayOf(company.toByte(), (company shr Byte.SIZE_BITS).toByte()) + filed.valueAt(0)
}

/** Why a scan failed, for the log. */
private fun reason(errorCode: Int): String =
    when (errorCode) {
        ScanCallback.SCAN_FAILED_APPLICATION_REGISTRATION_FAILED -> "Android refused the app"
        ScanCallback.SCAN_FAILED_INTERNAL_ERROR -> "internal error in Android"
        ScanCallback.SCAN_FAILED_FEATURE_UNSUPPORTED -> "this phone does not support it"
        ScanCallback.SCAN_FAILED_OUT_OF_HARDWARE_RESOURCES -> "too many scans on this phone"
        ScanCallback.SCAN_FAILED_SCANNING_TOO_FREQUENTLY -> "started too often, wait a while"
        else -> "code $errorCode"
    }
