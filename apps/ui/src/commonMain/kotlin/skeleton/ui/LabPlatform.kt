package skeleton.ui

import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio

/** What the wireless lab needs of its device: the radios and the motion sensors. */
interface LabPlatform {
    /** Set before anything is asked for. Every report must arrive on the main thread. */
    var report: (LabEvent) -> Unit

    fun bluetooth(): Radio

    fun uwb(): Radio

    /** Card emulation, and not reading cards. */
    fun nfc(): Radio

    /**
     * Asks for the permissions, then reports what each radio can do. iOS asks only once and by
     * itself, so there it opens the app's settings instead.
     */
    fun askForRadios()

    fun perform(effect: LabEffect)

    fun close()
}
