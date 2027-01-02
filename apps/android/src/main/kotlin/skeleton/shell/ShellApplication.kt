package skeleton.shell

import android.app.Application
import android.content.Context
import androidx.core.content.edit
import skeleton.ui.AppState
import skeleton.ui.TextStore

/** Holds the one state that everything in the process shares, with or without an activity. */
class ShellApplication : Application() {
    private val timer by lazy { PreferencesStore(this, "timer") }

    internal val platform by lazy { AndroidTimerPlatform(this, timer) }

    val state: AppState by lazy {
        AppState(
            settings = PreferencesStore(this, "settings"),
            timer = timer,
            platform = platform,
        )
    }
}

private class PreferencesStore(context: Context, private val name: String) : TextStore {
    private val preferences = context.getSharedPreferences(name, Context.MODE_PRIVATE)

    override fun load(): String? = preferences.getString(name, null)

    override fun save(text: String) = preferences.edit { putString(name, text) }
}
