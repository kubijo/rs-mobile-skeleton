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
import skeleton.core.Screen
import skeleton.core.Shell
import skeleton.core.TabItem
import skeleton.core.TimerId
import skeleton.core.ViewState
import skeleton.core.barStyle

/** A platform makes one and keeps it, so that turning the phone does not reset anything. */
class AppState(store: SettingsStore) {
    // On the main thread, events reach the core one at a time and in order.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val shell = ShellModel()
    val settings = SettingsModel(store)
    val key = KeyModel(scope)

    fun close() {
        scope.cancel()
        key.close()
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

    fun close() = core.close()
}
