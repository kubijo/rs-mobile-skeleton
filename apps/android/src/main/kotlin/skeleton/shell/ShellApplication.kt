package skeleton.shell

import android.app.Application
import android.content.Context
import java.util.TimeZone
import kotlin.time.Clock
import kotlin.time.Duration.Companion.milliseconds
import skeleton.core.FocusEffect
import skeleton.core.Moment
import skeleton.core.UtcOffset
import skeleton.ui.AppState
import skeleton.ui.TextStore
import skeleton.ui.TimerPlatform

/** Holds the one state that everything in the process shares, with or without an activity. */
class ShellApplication : Application() {
    val state: AppState by lazy {
        AppState(
            settings = PreferencesStore(this, "settings"),
            timer = PreferencesStore(this, "timer"),
            platform = AndroidTimerPlatform(),
        )
    }
}

private class PreferencesStore(context: Context, private val name: String) : TextStore {
    private val preferences = context.getSharedPreferences(name, Context.MODE_PRIVATE)

    override fun load(): String? = preferences.getString(name, null)

    override fun save(text: String) = preferences.edit().putString(name, text).apply()
}

private class AndroidTimerPlatform : TimerPlatform {
    override fun now(): Moment {
        val at = Clock.System.now()
        val offset = TimeZone.getDefault().getOffset(at.toEpochMilliseconds()).milliseconds
        return Moment(at, UtcOffset(offset.inWholeSeconds.toInt()))
    }

    override fun perform(effect: FocusEffect) = Unit

    override fun askToAnnounce(answer: (Boolean) -> Unit) = answer(false)
}
