package skeleton.shell.lab

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.nfc.NfcAdapter
import android.nfc.cardemulation.CardEmulation

/**
 * Puts the lab's card before the phone's wallet, while the app is on screen and the card is on.
 *
 * Android otherwise shows a reader to the wallet first, and Google's asks for a fingerprint.
 */
class CardPreference(context: Context) {
    private val service = ComponentName(context, CardService::class.java)
    private val emulation by lazy {
        NfcAdapter.getDefaultAdapter(context)?.let(CardEmulation::getInstance)
    }

    /** Android refuses the request from any other activity. */
    private var resumed: Activity? = null

    /** Android forgets the preference at every pause. */
    fun onResume(activity: Activity) {
        resumed = activity
        if (LabHub.lab.view().cardOn) request()
    }

    fun onPause() {
        if (LabHub.lab.view().cardOn) withdraw()
        resumed = null
    }

    fun request() {
        resumed?.let { emulation?.setPreferredService(it, service) }
    }

    fun withdraw() {
        resumed?.let { emulation?.unsetPreferredService(it) }
    }
}
