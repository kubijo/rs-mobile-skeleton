package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.time.TimeSource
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
import skeleton.core.Radio
import skeleton.core.Screen
import skeleton.core.Shell
import skeleton.core.TabItem
import skeleton.core.TimerId
import skeleton.core.ViewState
import skeleton.core.barStyle

/** A platform makes one and keeps it, so that turning the phone does not reset anything. */
class AppState(platform: LabPlatform, store: SettingsStore, lab: Lab = Lab()) {
    // On the main thread, events reach the core one at a time and in order.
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

/** Shared, because on Android an old and a new screen can both tick the same [Lab] for a while. */
private val CLOCK = TimeSource.Monotonic.markNow()

class LabModel(private val lab: Lab, private val platform: LabPlatform) {
    var view: LabView by mutableStateOf(lab.view())
        private set

    init {
        platform.report = ::send
        // On Android the lab can outlive a screen, whose scan and connections went with its
        // platform. This one starts with none, so there is nothing here to carry out the effects.
        // The old screen may close only after this, so it cannot be the one to do it.
        view = lab.handle(LabEvent.BluetoothChanged(Radio.UNKNOWN)).view
    }

    fun refreshRadios() {
        send(LabEvent.BluetoothChanged(platform.bluetooth()))
        send(LabEvent.UwbChanged(platform.uwb()))
        send(LabEvent.NfcChanged(platform.nfc()))
    }

    fun askForRadios() = platform.askForRadios()

    /** Lets the lab drop readers that are no longer heard. */
    fun tick() = send(LabEvent.ClockTicked(CLOCK.elapsedNow()))

    fun send(event: LabEvent) = show(lab.handle(event))

    /** Public, as Android's card service takes steps with the same [Lab]. */
    fun show(step: LabStep) {
        view = step.view
        step.effects.forEach { effect: LabEffect -> platform.perform(effect) }
    }

    internal fun close() = platform.close()
}
