package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import skeleton.core.Preferences
import skeleton.core.Settings
import skeleton.core.SettingsEffect
import skeleton.core.SettingsEvent
import skeleton.core.SettingsStep

/**
 * Where a device keeps the app's settings: one piece of text, which only the core reads.
 *
 * Each platform implements it with its own storage; a gallery or a test keeps the text in memory.
 */
interface SettingsStore {
    /** The text last saved, or `null` if nothing has been. */
    fun load(): String?

    /** Keeps `text` for the next time the app starts, replacing what was there. */
    fun save(text: String)
}

/** A store that forgets when the app stops, for a gallery, a preview or a test. */
class MemorySettingsStore(private var text: String? = null) : SettingsStore {
    override fun load(): String? = text

    override fun save(text: String) {
        this.text = text
    }
}

/**
 * The settings on this side of the core: show what it says they are, pass it what the person
 * changes, and keep the text it asks to have kept.
 */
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
