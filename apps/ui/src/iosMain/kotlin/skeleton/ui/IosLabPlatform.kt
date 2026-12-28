package skeleton.ui

import kotlin.time.DurationUnit
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import platform.Foundation.NSData
import platform.Foundation.NSURL
import platform.Foundation.create
import platform.UIKit.UIApplication
import platform.UIKit.UIApplicationOpenSettingsURLString
import platform.posix.memcpy
import skeleton.core.Acceleration
import skeleton.core.Distance
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger
import skeleton.core.ReaderId
import skeleton.core.RotationRate
import skeleton.core.SignalStrength
import skeleton.core.labIdentifiers

/**
 * The phone's radios and sensors, which Swift implements: Apple's card emulation is only for Swift.
 *
 * Everything is called, and calls back, on the main thread.
 *
 * Only plain values cross, as Kotlin does not properly export its value classes to Swift.
 *
 * A radio's state is the position of its value in the core's [Radio].
 */
@Suppress("TooManyFunctions") // One for each thing the core can ask of a radio or a sensor.
interface IosRadios {
    /**
     * Makes iOS ask for Bluetooth, so it waits until the lab's screen appears.
     *
     * [ranging] is the service, what the phone writes and what it is notified on, in that order.
     */
    @Suppress("LongParameterList") // The identifiers cross to Swift one string at a time.
    fun start(
        service: String,
        challenge: String,
        response: String,
        verdict: String,
        signal: String,
        ranging: List<String>,
        sink: IosRadioSink,
    )

    fun bluetooth(): Int

    fun uwb(): Int

    fun nfc(): Int

    fun startScan()

    fun stopScan()

    fun connect(reader: String, withinSeconds: Double)

    fun disconnect(reader: String)

    fun write(reader: String, bytes: NSData)

    /** Does nothing with a reader that has no such characteristic. */
    fun writeSignal(reader: String, bytes: NSData)

    fun writeRanging(reader: String, bytes: NSData)

    /** What the reader needs in return goes to [IosRadioSink.rangingConfigured]. */
    fun startRanging(reader: String, accessory: NSData)

    fun stopRanging(reader: String)

    fun startMotion()

    fun stopMotion()

    fun startCard()

    fun stopCard()

    fun close()
}

/** Where Swift sends what the radios and sensors report. */
@Suppress("TooManyFunctions") // One for each thing a radio or a sensor can report.
class IosRadioSink internal constructor(private val platform: IosLabPlatform) {
    fun bluetoothChanged(state: Int) = platform.report(LabEvent.BluetoothChanged(radio(state)))

    fun nfcChanged(state: Int) = platform.report(LabEvent.NfcChanged(radio(state)))

    /** `manufacturer` is the advertised data with its company's identifier first. */
    fun readerSeen(reader: String, name: String?, manufacturer: NSData?, dbm: Int) {
        val strength = SignalStrength.reported(dbm) ?: return
        val data = manufacturer?.toByteArray()
        platform.report(LabEvent.ReaderSeen(ReaderId(reader), name, data, strength))
    }

    fun readerConnected(reader: String) =
        platform.report(LabEvent.ReaderConnected(ReaderId(reader)))

    fun connectFailed(reader: String, reason: String) =
        platform.report(LabEvent.ConnectFailed(ReaderId(reader), reason))

    fun readerDropped(reader: String) = platform.report(LabEvent.ReaderDropped(ReaderId(reader)))

    fun rssiRead(reader: String, dbm: Int) {
        val strength = SignalStrength.reported(dbm) ?: return
        platform.report(LabEvent.RssiRead(ReaderId(reader), strength))
    }

    fun challengeReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.ChallengeReceived(ReaderId(reader), bytes.toByteArray()))

    fun verdictReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.VerdictReceived(ReaderId(reader), bytes.toByteArray()))

    fun rangingAvailable(reader: String) =
        platform.report(LabEvent.RangingAvailable(ReaderId(reader)))

    fun rangingReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.RangingReceived(ReaderId(reader), bytes.toByteArray()))

    fun rangingConfigured(reader: String, bytes: NSData) =
        platform.report(LabEvent.RangingConfigured(ReaderId(reader), bytes.toByteArray()))

    fun ranged(reader: String, metres: Float) =
        platform.report(LabEvent.Ranged(ReaderId(reader), Distance.metres(metres)))

    fun rangingEnded(reader: String, reason: String) =
        platform.report(LabEvent.RangingEnded(ReaderId(reader), reason))

    fun moved(g: Float, radiansPerSecond: Float) =
        platform.report(LabEvent.Moved(Acceleration(g), RotationRate(radiansPerSecond)))

    /** Returns the answer for the NFC reader, or `null` for none. */
    fun commandReceived(bytes: NSData): NSData? = platform.answerTo(bytes.toByteArray())?.toNSData()

    fun fieldLost() = platform.report(LabEvent.FieldLost)
}

internal class IosLabPlatform(private val radios: IosRadios) : LabPlatform {
    override var report: (LabEvent) -> Unit = {}

    private val sink = IosRadioSink(this)
    private var started = false
    private var answer: ByteArray? = null

    private fun start() {
        if (started) return
        started = true
        val identifiers = labIdentifiers()
        radios.start(
            identifiers.service.toString(),
            identifiers.challenge.toString(),
            identifiers.response.toString(),
            identifiers.verdict.toString(),
            identifiers.signal.toString(),
            listOf(
                    identifiers.rangingService,
                    identifiers.rangingWrite,
                    identifiers.rangingNotify,
                )
                .map { it.toString() },
            sink,
        )
    }

    override fun bluetooth(): Radio {
        start()
        return radio(radios.bluetooth())
    }

    override fun uwb(): Radio {
        start()
        return radio(radios.uwb())
    }

    override fun nfc(): Radio {
        start()
        return radio(radios.nfc())
    }

    // iOS asks on its own, when the radios or the first ranging session start.
    // After a refusal only its Settings can change the answer.
    override fun askForRadios() {
        val settings = NSURL.URLWithString(UIApplicationOpenSettingsURLString) ?: return
        UIApplication.sharedApplication.openURL(
            settings,
            options = emptyMap<Any?, Any>(),
            completionHandler = null,
        )
    }

    override fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> radios.startScan()
            is LabEffect.StopScan -> radios.stopScan()
            is LabEffect.Connect ->
                radios.connect(effect.reader.text, effect.within.toDouble(DurationUnit.SECONDS))
            is LabEffect.Disconnect -> radios.disconnect(effect.reader.text)
            is LabEffect.WriteResponse -> radios.write(effect.reader.text, effect.bytes.toNSData())
            is LabEffect.WriteSignal ->
                radios.writeSignal(effect.reader.text, effect.bytes.toNSData())
            is LabEffect.PrepareRanging,
            is LabEffect.WriteRanging,
            is LabEffect.StartAppleRanging,
            is LabEffect.StartFiraRanging,
            is LabEffect.StopRanging -> range(effect)
            is LabEffect.StartMotion -> radios.startMotion()
            is LabEffect.StopMotion -> radios.stopMotion()
            is LabEffect.StartCard -> radios.startCard()
            is LabEffect.StopCard -> radios.stopCard()
            // `answerTo` returns it.
            is LabEffect.AnswerCommand -> answer = effect.bytes
        }
    }

    private fun range(effect: LabEffect) {
        when (effect) {
            // An iPhone has nothing to prepare until it has the reader's data.
            is LabEffect.PrepareRanging ->
                report(LabEvent.RangingPrepared(effect.reader, Ranger.Apple))
            is LabEffect.WriteRanging ->
                radios.writeRanging(effect.reader.text, effect.bytes.toNSData())
            is LabEffect.StartAppleRanging ->
                radios.startRanging(effect.reader.text, effect.accessory.toNSData())
            // iOS gives an app no way to join a session on bare parameters.
            is LabEffect.StartFiraRanging ->
                report(LabEvent.RangingEnded(effect.reader, "an iPhone needs accessory data"))
            is LabEffect.StopRanging -> radios.stopRanging(effect.reader.text)
            else -> Unit
        }
    }

    /** [perform] leaves the core's answer in [answer] while this reports the command. */
    fun answerTo(command: ByteArray): ByteArray? {
        answer = null
        report(LabEvent.CommandReceived(command))
        return answer
    }

    override fun close() = radios.close()
}

private fun radio(state: Int): Radio = Radio.entries.getOrElse(state) { Radio.UNKNOWN }

@OptIn(ExperimentalForeignApi::class)
private fun NSData.toByteArray(): ByteArray {
    val size = length.toInt()
    val bytes = ByteArray(size)
    if (size > 0) {
        bytes.usePinned { pinned -> memcpy(pinned.addressOf(0), this.bytes, length) }
    }
    return bytes
}

@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)
private fun ByteArray.toNSData(): NSData =
    if (isEmpty()) {
        NSData()
    } else {
        usePinned { pinned -> NSData.create(bytes = pinned.addressOf(0), length = size.convert()) }
    }
