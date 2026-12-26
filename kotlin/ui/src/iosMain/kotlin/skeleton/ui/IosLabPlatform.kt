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
import skeleton.core.labIdentifiers

/**
 * The phone's radios and sensors on iOS, in plain values. Swift implements it.
 *
 * Kotlin could call Bluetooth and the motion sensors itself, but Apple's card emulation exists only
 * for Swift, so the three live together on that side and this is the line between the two.
 * Everything here is called, and calls back, on the main thread. A radio's state is a number: the
 * position of its value in the core's `Radio`, which is unknown, unsupported, unauthorized, off,
 * on.
 */
@Suppress("TooManyFunctions") // One for each thing the core can ask of a radio or a sensor.
interface IosRadios {
    /**
     * Creates the radios' owners. This is what makes iOS ask the person for Bluetooth, so it is
     * called when the lab's screen first appears and not before. The four identifiers name the
     * lab's Bluetooth service and its characteristics.
     */
    fun start(
        service: String,
        challenge: String,
        response: String,
        verdict: String,
        sink: IosRadioSink,
    )

    fun bluetooth(): Int

    fun nfc(): Int

    fun startScan()

    fun stopScan()

    fun connect(reader: String)

    fun disconnect(reader: String)

    fun write(reader: String, bytes: NSData)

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
            sink,
        )
    }

    override fun bluetooth(): Radio {
        start()
        return radio(radios.bluetooth())
    }

    override fun nfc(): Radio {
        start()
        return radio(radios.nfc())
    }

    // iOS asks on its own, once, when the radios start. After a refusal only Settings can change
    // the answer, so there is nothing here to ask again with.
    override fun askForBluetooth() = Unit

    override fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> radios.startScan()
            is LabEffect.StopScan -> radios.stopScan()
            is LabEffect.Connect -> radios.connect(effect.reader)
            is LabEffect.Disconnect -> radios.disconnect(effect.reader)
            is LabEffect.WriteResponse -> radios.write(effect.reader, effect.bytes.toNSData())
            is LabEffect.StartMotion -> radios.startMotion()
            is LabEffect.StopMotion -> radios.stopMotion()
            is LabEffect.StartCard -> radios.startCard()
            is LabEffect.StopCard -> radios.stopCard()
            // Handed back to the NFC session by `answerTo`.
            is LabEffect.AnswerCommand -> answer = effect.bytes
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
