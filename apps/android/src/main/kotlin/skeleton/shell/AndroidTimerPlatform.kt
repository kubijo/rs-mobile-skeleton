package skeleton.shell

import android.app.AlarmManager
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.service.quicksettings.TileService
import androidx.glance.appwidget.updateAll
import java.util.TimeZone
import kotlin.time.Clock
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import skeleton.core.FocusEffect
import skeleton.core.Moment
import skeleton.core.UtcOffset
import skeleton.core.focusAhead
import skeleton.ui.TextStore
import skeleton.ui.TimerPlatform

internal class AndroidTimerPlatform(
    private val context: Context,
    private val timer: TextStore,
) : TimerPlatform {
    val notices = Notices(context)

    /** Opens the dialog that asks for the permission to notify, while an activity can. */
    var openDialog: (() -> Unit)? = null

    /** Draws the tile, while the system listens to it. */
    var drawTile: (() -> Unit)? = null

    /** The latest drawing of the widgets. */
    var drawing: Job? = null
        private set

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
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
            FocusEffect.RefreshSurfaces -> refresh()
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

    /** Draws the widgets and the tile, now and when what they show next changes by itself. */
    fun refresh() {
        // `TileService` ignores the request while it is listening, as it is after a tap.
        TileService.requestListeningState(context, ComponentName(context, TimerTile::class.java))
        // Later, because the model takes on its new view only after its effects.
        scope.launch { drawTile?.invoke() }
        // Televisions have none.
        if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_APP_WIDGETS)) return
        drawing = scope.launch { TimerWidget().updateAll(context) }
        val (_, next) = focusAhead(timer.load(), now())
        alarms.set(AlarmManager.RTC, next.from.toEpochMilliseconds(), context.toRedraw())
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
