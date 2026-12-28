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
 * Holds the lab for both the screen and [CardService].
 *
 * Android starts the service on its own when a reader selects the lab's application.
 */
object LabHub {
    val lab = Lab()

    /** The radios the lab works with, while there is a screen. */
    var platform: AndroidLabPlatform? = null

    /** Shows the screen, while there is one, what a card exchange changed. */
    @Volatile var screen: ((LabStep) -> Unit)? = null
}

/** The status for a card that is switched off. */
@Suppress("MagicNumber") private val NOT_FOUND = byteArrayOf(0x6A, 0x82.toByte())

/** The phone as a contactless card, for readers that select what `res/xml/lab_card.xml` names. */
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

class AndroidLabPlatform(private val application: Application) : LabPlatform {
    override var report: (LabEvent) -> Unit = {}

    /** Only an activity can ask, so it sets this and calls [permissionsAnswered] afterwards. */
    var askForPermissions: ((List<String>) -> Unit)? = null

    val cardPreference = CardPreference(application)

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

    fun permissionsAnswered() {
        report(LabEvent.BluetoothChanged(bluetooth()))
        report(LabEvent.UwbChanged(uwb()))
        report(LabEvent.NfcChanged(nfc()))
    }

    override fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> central.startScan()
            is LabEffect.StopScan -> central.stopScan()
            is LabEffect.Connect -> central.connect(effect.reader, effect.within)
            is LabEffect.Disconnect -> central.disconnect(effect.reader)
            is LabEffect.WriteResponse -> central.write(effect.reader, effect.bytes)
            is LabEffect.WriteSignal -> central.writeSignal(effect.reader, effect.bytes)
            is LabEffect.PrepareRanging,
            is LabEffect.WriteRanging,
            is LabEffect.StartFiraRanging,
            is LabEffect.StartAppleRanging,
            is LabEffect.StopRanging -> range(effect)
            is LabEffect.StartMotion -> motion.start()
            is LabEffect.StopMotion -> motion.stop()
            is LabEffect.StartCard -> cardPreference.request()
            is LabEffect.StopCard -> cardPreference.withdraw()
            // The card service is always registered and returns the answers itself.
            // The core decides whether there is one.
            is LabEffect.AnswerCommand -> Unit
        }
    }

    private fun range(effect: LabEffect) {
        when (effect) {
            is LabEffect.PrepareRanging -> ranger.prepare(effect.reader)
            is LabEffect.WriteRanging -> central.writeRanging(effect.reader, effect.bytes)
            is LabEffect.StartFiraRanging -> ranger.start(effect.reader, effect.session)
            is LabEffect.StartAppleRanging ->
                report(LabEvent.RangingEnded(effect.reader, "not an iPhone"))
            is LabEffect.StopRanging -> ranger.stop(effect.reader)
            else -> Unit
        }
    }

    override fun close() {
        application.unregisterReceiver(bluetoothSwitched)
        central.close()
        ranger.close()
        motion.stop()
    }
}
