package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import skeleton.core.Preferences
import skeleton.core.Settings
import skeleton.core.SettingsEffect
import skeleton.core.SettingsEvent
import skeleton.core.SettingsStep

/** Keeps one piece of text on the device, which only the core reads. */
interface SettingsStore {
    /** The text last saved, or `null` if nothing has been. */
    fun load(): String?

    fun save(text: String)
}

/** For tests: it forgets when the app stops. */
class MemorySettingsStore(private var text: String? = null) : SettingsStore {
    override fun load(): String? = text

    override fun save(text: String) {
        this.text = text
    }
}

class SettingsModel(private val store: SettingsStore) {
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

    internal fun close() = preferences.close()
}
