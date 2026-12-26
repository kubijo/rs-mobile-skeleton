package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import skeleton.core.BarStyle
import skeleton.core.Core
import skeleton.core.Effect
import skeleton.core.Event
import skeleton.core.Lab
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.LabStep
import skeleton.core.LabView
import skeleton.core.Screen
import skeleton.core.Shell
import skeleton.core.TabItem
import skeleton.core.TimerId
import skeleton.core.ViewState
import skeleton.core.barStyle

/**
 * Everything the screens show, for as long as the app runs.
 *
 * A platform makes one of these and hands it to [App]. It outlives any one screen, so turning the
 * phone or leaving and returning does not reset the lock or the lab.
 */
class AppState(platform: LabPlatform, store: SettingsStore, lab: Lab = Lab()) {
    // Everything runs on the main thread, so events reach the core one at a time and in order.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val shell = ShellModel()
    val settings = SettingsModel(store)
    val key = KeyModel(scope)
    val lab = LabModel(lab, platform)

    fun close() {
        scope.cancel()
        key.close()
        lab.close()
        settings.close()
        shell.close()
    }
}

/** The app's frame: the core says which screens there are and which one is showing. */
class ShellModel {
    private val shell = Shell()

    val style: BarStyle = barStyle()

    var tabs: List<TabItem> by mutableStateOf(shell.tabs())
        private set

    val selected: Screen
        get() = tabs.first { it.selected }.screen

    fun select(screen: Screen) {
        tabs = shell.select(screen)
    }

    internal fun close() = shell.close()
}

/**
 * The lock's logic on this side of the core: pass events in, show what comes back, and run the
 * timers the core asks for.
 */
class KeyModel(private val scope: CoroutineScope) {
    private val core = Core()
    private val timers = mutableMapOf<TimerId, Job>()

    var view: ViewState by mutableStateOf(core.view())
        private set

    fun send(event: Event) {
        val step = core.handle(event)
        view = step.view
        step.effects.forEach(::perform)
    }

    private fun perform(effect: Effect) {
        when (effect) {
            is Effect.StartTimer -> timers[effect.id] = scope.launch {
                    delay(effect.after)
                    timers.remove(effect.id)
                    send(Event.TimerFired(effect.id))
                }
            is Effect.CancelTimer -> timers.remove(effect.id)?.cancel()
        }
    }

    internal fun close() = core.close()
}

/** The lab screen's logic: pass events to the core, show what it returns, do what it asks. */
class LabModel(private val lab: Lab, private val platform: LabPlatform) {
    var view: LabView by mutableStateOf(lab.view())
        private set

    init {
        platform.report = ::send
    }

    /**
     * Tells the core what the radios can do now: when the screen appears, and after the person
     * answers a permission prompt.
     */
    fun refreshRadios() {
        send(LabEvent.BluetoothChanged(platform.bluetooth()))
        send(LabEvent.UwbChanged(platform.uwb()))
        send(LabEvent.NfcChanged(platform.nfc()))
    }

    fun askForRadios() = platform.askForRadios()

    fun send(event: LabEvent) = show(lab.handle(event))

    /**
     * Shows a step the core took and does what it asked. Public for a platform that feeds the same
     * core from outside the screen, as Android's card service does.
     */
    fun show(step: LabStep) {
        view = step.view
        step.effects.forEach { effect: LabEffect -> platform.perform(effect) }
    }

    internal fun close() = platform.close()
}
