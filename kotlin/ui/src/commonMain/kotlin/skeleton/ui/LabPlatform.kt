package skeleton.ui

import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio

/**
 * What the wireless lab needs of the device it runs on: its radios and its motion sensors.
 *
 * This is the one place the shared screens meet a platform. Android and iOS each implement it with
 * their own APIs; a gallery or a test implements it with values it controls, and the screens cannot
 * tell the difference.
 */
interface LabPlatform {
    /**
     * Where the platform sends what its radios and sensors report. The lab's model sets it before
     * it asks for anything, and every report must arrive on the main thread.
     */
    var report: (LabEvent) -> Unit

    /** What Bluetooth can do right now. */
    fun bluetooth(): Radio

    /** What ultra-wideband ranging can do right now. */
    fun uwb(): Radio

    /** What NFC card emulation can do right now. */
    fun nfc(): Radio

    /**
     * Asks the person to allow the radios that need allowing. The platform reports
     * [LabEvent.BluetoothChanged] and [LabEvent.UwbChanged] once they have answered.
     */
    fun askForRadios()

    /** Does one thing the core asked for. */
    fun perform(effect: LabEffect)

    /** Stops every radio and sensor this object started. */
    fun close()
}
