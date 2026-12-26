package skeleton.shell.lab

import android.app.Application
import android.bluetooth.BluetoothAdapter
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.nfc.NfcAdapter
import android.nfc.cardemulation.HostApduService
import android.os.Bundle
import androidx.core.content.ContextCompat
import skeleton.core.Lab
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.LabStep
import skeleton.core.Radio
import skeleton.core.labIdentifiers
import skeleton.ui.LabPlatform

/**
 * Where the lab's one core object lives.
 *
 * Android starts [CardService] on its own when an NFC reader selects the lab's application, with or
 * without the lab's screen, so the object both of them use cannot belong to either.
 */
object LabHub {
    val lab = Lab()

    /** The screen's model, while there is one, to be shown what a card exchange changed. */
    @Volatile var screen: ((LabStep) -> Unit)? = null
}

/** Status: the card is switched off, so there is nothing here to select. */
@Suppress("MagicNumber") private val NOT_FOUND = byteArrayOf(0x6A, 0x82.toByte())

/**
 * The phone as a contactless card. Android routes a reader's commands here once the reader has
 * selected the application `res/xml/lab_card.xml` names; the core writes every answer.
 */
class CardService : HostApduService() {
    override fun processCommandApdu(commandApdu: ByteArray, extras: Bundle?): ByteArray {
        val step = LabHub.lab.handle(LabEvent.CommandReceived(commandApdu))
        LabHub.screen?.invoke(step)
        return step.effects.filterIsInstance<LabEffect.AnswerCommand>().firstOrNull()?.bytes
            ?: NOT_FOUND
    }

    override fun onDeactivated(reason: Int) {
        LabHub.screen?.invoke(LabHub.lab.handle(LabEvent.FieldLost))
    }
}

/** Android's radios and sensors, as the shared lab screen asks for them. */
class AndroidLabPlatform(private val application: Application) : LabPlatform {
    override var report: (LabEvent) -> Unit = {}

    /**
     * Shows the system's permission prompt. Only a screen can, so the activity sets this while it
     * exists, and calls [permissionsAnswered] with the outcome.
     */
    var askForPermissions: ((List<String>) -> Unit)? = null

    private val central = BleCentral(application, labIdentifiers()) { report(it) }
    private val ranger = UwbRanger(application) { report(it) }
    private val motion =
        Motion(application) { acceleration, rotation ->
            report(LabEvent.Moved(acceleration, rotation))
        }

    private val bluetoothSwitched =
        object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = permissionsAnswered()
        }

    init {
        ContextCompat.registerReceiver(
            application,
            bluetoothSwitched,
            IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    override fun bluetooth(): Radio = central.radio()

    override fun uwb(): Radio = ranger.radio()

    override fun nfc(): Radio {
        val adapter = NfcAdapter.getDefaultAdapter(application)
        val emulates =
            application.packageManager.hasSystemFeature(
                PackageManager.FEATURE_NFC_HOST_CARD_EMULATION
            )
        return when {
            adapter == null || !emulates -> Radio.UNSUPPORTED
            adapter.isEnabled -> Radio.ON
            else -> Radio.OFF
        }
    }

    override fun askForRadios() {
        askForPermissions?.invoke(BleCentral.permissions() + ranger.permissions())
    }

    /** The person answered a prompt, or switched Bluetooth: tell the core where things stand. */
    fun permissionsAnswered() {
        report(LabEvent.BluetoothChanged(bluetooth()))
        report(LabEvent.UwbChanged(uwb()))
        report(LabEvent.NfcChanged(nfc()))
    }

    override fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> central.startScan()
            is LabEffect.StopScan -> central.stopScan()
            is LabEffect.Connect -> central.connect(effect.reader)
            is LabEffect.Disconnect -> central.disconnect(effect.reader)
            is LabEffect.WriteResponse -> central.write(effect.reader, effect.bytes)
            is LabEffect.PrepareRanging -> ranger.prepare(effect.reader)
            is LabEffect.WriteRanging -> central.writeRanging(effect.reader, effect.bytes)
            is LabEffect.StartFiraRanging -> ranger.start(effect.reader, effect.session)
            // Android has no part in Apple's protocol, and never says it does.
            is LabEffect.StartAppleRanging ->
                report(LabEvent.RangingEnded(effect.reader, "not an iPhone"))
            is LabEffect.StopRanging -> ranger.stop(effect.reader)
            is LabEffect.StartMotion -> motion.start()
            is LabEffect.StopMotion -> motion.stop()
            // The card service is always registered; the core's own switch decides whether it
            // answers, and the service returns the answer to Android itself.
            is LabEffect.StartCard,
            is LabEffect.StopCard,
            is LabEffect.AnswerCommand -> Unit
        }
    }

    override fun close() {
        application.unregisterReceiver(bluetoothSwitched)
        central.close()
        ranger.close()
        motion.stop()
    }
}
