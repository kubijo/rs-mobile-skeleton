package skeleton.shell

import android.app.AlarmManager
import android.content.Context
import android.os.Build
import java.util.TimeZone
import kotlin.time.Clock
import kotlin.time.Duration.Companion.milliseconds
import skeleton.core.FocusEffect
import skeleton.core.Moment
import skeleton.core.UtcOffset
import skeleton.ui.TimerPlatform

internal class AndroidTimerPlatform(private val context: Context) : TimerPlatform {
    val notices = Notices(context)

    /** Opens the dialog that asks for the permission to notify, while an activity can. */
    var openDialog: (() -> Unit)? = null

    private val alarms = context.getSystemService(AlarmManager::class.java)
    private var waiting: ((Boolean) -> Unit)? = null

    override fun now(): Moment {
        val at = Clock.System.now()
        val offset = TimeZone.getDefault().getOffset(at.toEpochMilliseconds()).milliseconds
        return Moment(at, UtcOffset(offset.inWholeSeconds.toInt()))
    }

    override fun perform(effect: FocusEffect) {
        when (effect) {
            is FocusEffect.Save -> error("the timer's store saves, not its platform")
            is FocusEffect.WakeAt -> wake(effect)
            FocusEffect.CancelWake -> alarms.cancel(context.toWake())
            is FocusEffect.ShowSession -> notices.show(effect.session, effect.stop)
            FocusEffect.HideSession -> notices.hide()
            FocusEffect.RefreshSurfaces -> Unit
        }
    }

    private fun wake(effect: FocusEffect.WakeAt) {
        val at = effect.at.toEpochMilliseconds()
        val intent = context.toWake(effect.announcement)
        // Otherwise it comes when it suits Android, within minutes.
        val exact = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()
        if (exact) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
        else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
    }

    override fun askToAnnounce(answer: (Boolean) -> Unit) {
        val open = openDialog
        if (notices.allowed || open == null) {
            answer(notices.allowed)
        } else {
            waiting = answer
            open()
        }
    }

    fun answered(allowed: Boolean) {
        waiting?.invoke(allowed)
        waiting = null
    }
}
