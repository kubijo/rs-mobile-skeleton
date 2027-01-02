package skeleton.shell

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import skeleton.core.Announcement
import skeleton.core.FocusEvent

private const val START = "skeleton.shell.START"
private const val STOP = "skeleton.shell.STOP"
private const val WAKE = "skeleton.shell.WAKE"
private const val REDRAW = "skeleton.shell.REDRAW"
private const val TITLE = "title"
private const val TEXT = "text"

/**
 * Reaches the timer without an activity.
 *
 * Android wakes the app through it at the end of a session. It also does when the device has
 * started, which drops every alarm, and when its clock or its time zone was changed.
 */
class TimerReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as ShellApplication
        app.state.timer.send(
            when (intent.action) {
                START -> FocusEvent.StartRequested
                STOP -> FocusEvent.StopRequested
                else -> FocusEvent.Resumed
            }
        )
        val title = intent.getStringExtra(TITLE)
        val text = intent.getStringExtra(TEXT)
        if (title != null && text != null) app.platform.notices.announce(Announcement(title, text))

        // Once this returns Android may stop the process, with the widget half drawn.
        app.platform.drawing?.let { drawing ->
            val pending = goAsync()
            drawing.invokeOnCompletion { pending.finish() }
        }
    }
}

internal fun Context.startIntent(): Intent = intentOf(START)

internal fun Context.stopIntent(): Intent = intentOf(STOP)

internal fun Context.toStop(): PendingIntent = broadcast(stopIntent())

internal fun Context.toRedraw(): PendingIntent = broadcast(intentOf(REDRAW))

/** The one there already is takes on the new [announcement]. */
internal fun Context.toWake(announcement: Announcement? = null): PendingIntent =
    broadcast(
        intentOf(WAKE).putExtra(TITLE, announcement?.title).putExtra(TEXT, announcement?.text)
    )

private fun Context.intentOf(action: String): Intent =
    Intent(action).setClass(this, TimerReceiver::class.java)

private fun Context.broadcast(intent: Intent): PendingIntent =
    PendingIntent.getBroadcast(
        this,
        0,
        intent,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
