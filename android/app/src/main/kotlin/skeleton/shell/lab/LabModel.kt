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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import uniffi.skeleton_core.Lab
import uniffi.skeleton_core.LabEffect
import uniffi.skeleton_core.LabEvent
import uniffi.skeleton_core.LabStep
import uniffi.skeleton_core.LabView
import uniffi.skeleton_core.Radio
import uniffi.skeleton_core.labIdentifiers

/**
 * Where the lab's one core object lives.
 *
 * Android starts [CardService] on its own when an NFC reader selects the lab's application, with or
 * without the lab's screen, so the object both of them use cannot belong to either.
 */
object LabHub {
    val lab = Lab()

    /** The screen, while there is one, to be shown what a card exchange changed. */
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

/** The lab screen's logic: pass events to the core, show what it returns, do what it asks. */
class LabModel(application: Application) : AndroidViewModel(application) {
    private val lab = LabHub.lab
    private val central = BleCentral(application, labIdentifiers(), ::send)
    private val motion =
        Motion(application) { acceleration, rotation ->
            send(LabEvent.Moved(acceleration, rotation))
        }

    var view: LabView by mutableStateOf(lab.view())
        private set

    private val bluetoothSwitched =
        object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = refreshRadios()
        }

    init {
        LabHub.screen = { step -> view = step.view }
        ContextCompat.registerReceiver(
            application,
            bluetoothSwitched,
            IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        refreshRadios()
    }

    /**
     * Tells the core what the radios can do now: after a permission answer, or a return to the
     * screen.
     */
    fun refreshRadios() {
        send(LabEvent.BluetoothChanged(central.radio()))
        send(LabEvent.NfcChanged(nfc()))
    }

    fun send(event: LabEvent) {
        val step = lab.handle(event)
        view = step.view
        step.effects.forEach(::perform)
    }

    private fun perform(effect: LabEffect) {
        when (effect) {
            is LabEffect.StartScan -> central.startScan()
            is LabEffect.StopScan -> central.stopScan()
            is LabEffect.Connect -> central.connect(effect.reader)
            is LabEffect.Disconnect -> central.disconnect(effect.reader)
            is LabEffect.WriteResponse -> central.write(effect.reader, effect.bytes)
            is LabEffect.StartMotion -> motion.start()
            is LabEffect.StopMotion -> motion.stop()
            // The card service is always registered; the core's own switch decides whether it
            // answers, and the service returns the answer to Android itself.
            is LabEffect.StartCard,
            is LabEffect.StopCard,
            is LabEffect.AnswerCommand -> Unit
        }
    }

    private fun nfc(): Radio {
        val application = getApplication<Application>()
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

    override fun onCleared() {
        super.onCleared()
        LabHub.screen = null
        getApplication<Application>().unregisterReceiver(bluetoothSwitched)
        central.close()
        motion.stop()
    }
}
