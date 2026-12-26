package skeleton.ui

import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import platform.Foundation.NSData
import platform.Foundation.create
import platform.posix.memcpy
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger
import skeleton.core.labIdentifiers

/**
 * The phone's radios and sensors on iOS, in plain values. Swift implements it.
 *
 * Kotlin could call Bluetooth and the motion sensors itself, but Apple's card emulation exists only
 * for Swift, so they all live together on that side and this is the line between the two.
 * Everything here is called, and calls back, on the main thread. A radio's state is a number: the
 * position of its value in the core's `Radio`, which is unknown, unsupported, unauthorized, off,
 * on.
 */
@Suppress("TooManyFunctions") // One for each thing the core can ask of a radio or a sensor.
interface IosRadios {
    /**
     * Creates the radios' owners. This is what makes iOS ask the person for Bluetooth, so it is
     * called when the lab's screen first appears and not before. The five identifiers name the
     * lab's Bluetooth service and its characteristics.
     */
    @Suppress("LongParameterList") // The identifiers cross to Swift one string at a time.
    fun start(
        service: String,
        challenge: String,
        response: String,
        verdict: String,
        ranging: String,
        sink: IosRadioSink,
    )

    fun bluetooth(): Int

    fun uwb(): Int

    fun nfc(): Int

    fun startScan()

    fun stopScan()

    fun connect(reader: String)

    fun disconnect(reader: String)

    fun write(reader: String, bytes: NSData)

    /** Writes to the ranging characteristic. */
    fun writeRanging(reader: String, bytes: NSData)

    /**
     * Starts measuring the distance to a reader from its accessory configuration data. The data the
     * reader needs in return goes to [IosRadioSink.rangingConfigured].
     */
    fun startRanging(reader: String, accessory: NSData)

    fun stopRanging(reader: String)

    fun startMotion()

    fun stopMotion()

    fun startCard()

    fun stopCard()

    fun close()
}

/** Where the Swift side sends what the radios and sensors report. */
@Suppress("TooManyFunctions") // One for each thing a radio or a sensor can report.
class IosRadioSink internal constructor(private val platform: IosLabPlatform) {
    fun bluetoothChanged(state: Int) = platform.report(LabEvent.BluetoothChanged(radio(state)))

    fun nfcChanged(state: Int) = platform.report(LabEvent.NfcChanged(radio(state)))

    fun readerSeen(reader: String, name: String?, rssi: Int) =
        platform.report(LabEvent.ReaderSeen(reader, name, rssi.toShort()))

    fun readerConnected(reader: String) = platform.report(LabEvent.ReaderConnected(reader))

    fun connectFailed(reader: String, reason: String) =
        platform.report(LabEvent.ConnectFailed(reader, reason))

    fun readerDropped(reader: String) = platform.report(LabEvent.ReaderDropped(reader))

    fun rssiRead(reader: String, rssi: Int) =
        platform.report(LabEvent.RssiRead(reader, rssi.toShort()))

    fun challengeReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.ChallengeReceived(reader, bytes.toByteArray()))

    fun verdictReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.VerdictReceived(reader, bytes.toByteArray()))

    /** The reader has the ranging characteristic, and its notifications are on. */
    fun rangingAvailable(reader: String) = platform.report(LabEvent.RangingAvailable(reader))

    fun rangingReceived(reader: String, bytes: NSData) =
        platform.report(LabEvent.RangingReceived(reader, bytes.toByteArray()))

    /** The phone's side of a session: what the reader's firmware needs to join it. */
    fun rangingConfigured(reader: String, bytes: NSData) =
        platform.report(LabEvent.RangingConfigured(reader, bytes.toByteArray()))

    fun ranged(reader: String, centimetres: Int) =
        platform.report(LabEvent.Ranged(reader, centimetres.coerceAtLeast(0).toUInt()))

    fun rangingEnded(reader: String, reason: String) =
        platform.report(LabEvent.RangingEnded(reader, reason))

    fun moved(acceleration: Float, rotation: Float) =
        platform.report(LabEvent.Moved(acceleration, rotation))

    /**
     * A command from an NFC reader. The core's answer comes straight back, for the session to
     * return to the reader; `null` means not to answer.
     */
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
            identifiers.service,
            identifiers.challenge,
            identifiers.response,
            identifiers.verdict,
            identifiers.ranging,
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

    // iOS asks on its own: for Bluetooth when the radios start, for ranging when the first session
    // does. After a refusal only Settings can change the answer, so there is nothing here to ask
    // again with.
    override fun askForRadios() = Unit

    override fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> radios.startScan()
            is LabEffect.StopScan -> radios.stopScan()
            is LabEffect.Connect -> radios.connect(effect.reader)
            is LabEffect.Disconnect -> radios.disconnect(effect.reader)
            is LabEffect.WriteResponse -> radios.write(effect.reader, effect.bytes.toNSData())
            is LabEffect.PrepareRanging,
            is LabEffect.WriteRanging,
            is LabEffect.StartAppleRanging,
            is LabEffect.StartFiraRanging,
            is LabEffect.StopRanging -> range(effect)
            is LabEffect.StartMotion -> radios.startMotion()
            is LabEffect.StopMotion -> radios.stopMotion()
            is LabEffect.StartCard -> radios.startCard()
            is LabEffect.StopCard -> radios.stopCard()
            // Handed back to the NFC session by `answerTo`.
            is LabEffect.AnswerCommand -> answer = effect.bytes
        }
    }

    /** Does what the core asked of the ultra-wideband radio. */
    private fun range(effect: LabEffect) {
        when (effect) {
            // An iPhone has nothing of its own to say until it has the reader's data.
            is LabEffect.PrepareRanging ->
                report(LabEvent.RangingPrepared(effect.reader, Ranger.Apple))
            is LabEffect.WriteRanging -> radios.writeRanging(effect.reader, effect.bytes.toNSData())
            is LabEffect.StartAppleRanging ->
                radios.startRanging(effect.reader, effect.accessory.toNSData())
            // iOS gives an app no way to join a session on bare parameters.
            is LabEffect.StartFiraRanging ->
                report(LabEvent.RangingEnded(effect.reader, "an iPhone needs accessory data"))
            is LabEffect.StopRanging -> radios.stopRanging(effect.reader)
            else -> Unit
        }
    }

    /** Puts a card command through the core and returns the answer it asked to be sent, if any. */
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
