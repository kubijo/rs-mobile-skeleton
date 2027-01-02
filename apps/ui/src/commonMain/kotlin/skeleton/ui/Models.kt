package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import skeleton.core.BarStyle
import skeleton.core.Preferences
import skeleton.core.Screen
import skeleton.core.ScreenLink
import skeleton.core.Settings
import skeleton.core.SettingsEffect
import skeleton.core.SettingsEvent
import skeleton.core.SettingsStep
import skeleton.core.Shell
import skeleton.core.TabItem
import skeleton.core.barStyle

/** A platform makes one and keeps it, so that turning the phone does not reset anything. */
class AppState(settings: TextStore, timer: TextStore, platform: TimerPlatform) {
    // On the main thread, events reach the core one at a time and in order.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val shell = ShellModel()
    val settings = SettingsModel(settings)
    val timer = TimerModel(timer, platform, scope)

    fun close() {
        scope.cancel()
        timer.close()
        settings.close()
        shell.close()
    }
}

class SettingsModel(private val store: TextStore) {
    private val preferences = Preferences(store.load())

    var settings: Settings by mutableStateOf(taken(preferences.start()))
        private set

    fun send(event: SettingsEvent) {
        settings = taken(preferences.handle(event))
    }

    private fun taken(step: SettingsStep): Settings {
        step.effects.forEach { effect ->
            when (effect) {
                is SettingsEffect.Save -> store.save(effect.text)
            }
        }
        return step.settings
    }

    fun close() = preferences.close()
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

    /** Shows the screen that [link] names, if it names one. */
    fun open(link: ScreenLink) {
        tabs = shell.open(link)
    }

    internal fun close() = shell.close()
}
