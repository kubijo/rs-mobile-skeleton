package skeleton.shell

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import androidx.core.app.NotificationCompat
import kotlin.time.Clock
import skeleton.core.Announcement
import skeleton.core.Screen
import skeleton.core.Session
import skeleton.core.linkTo

private const val RUNNING = "running"
private const val FINISHED = "finished"
private const val RUNNING_ID = 1
private const val FINISHED_ID = 2

/** What the app shows among the notifications, as long as it is allowed to. */
internal class Notices(private val context: Context) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    init {
        manager.createNotificationChannels(
            listOf(
                NotificationChannel(
                    RUNNING,
                    "Running session",
                    NotificationManager.IMPORTANCE_LOW,
                ),
                NotificationChannel(
                    FINISHED,
                    "Finished session",
                    NotificationManager.IMPORTANCE_HIGH,
                ),
            )
        )
    }

    val allowed: Boolean
        get() = manager.areNotificationsEnabled()

    /** Counts down by itself, and goes at the end by itself. */
    fun show(session: Session, stop: String) {
        val left = session.ends - Clock.System.now()
        if (!left.isPositive()) return
        manager.cancel(FINISHED_ID)
        manager.notify(
            RUNNING_ID,
            notice(RUNNING)
                .setContentTitle(session.title)
                .setWhen(session.ends.toEpochMilliseconds())
                .setUsesChronometer(true)
                .setChronometerCountDown(true)
                .setTimeoutAfter(left.inWholeMilliseconds)
                .setCategory(NotificationCompat.CATEGORY_STOPWATCH)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                // From Android 16 on it may also go into the status bar.
                .setRequestPromotedOngoing(true)
                .addAction(0, stop, context.toStop())
                .build(),
        )
    }

    fun hide() = manager.cancel(RUNNING_ID)

    fun announce(announcement: Announcement) {
        manager.notify(
            FINISHED_ID,
            notice(FINISHED)
                .setContentTitle(announcement.title)
                .setContentText(announcement.text)
                .setCategory(NotificationCompat.CATEGORY_ALARM)
                .setAutoCancel(true)
                .build(),
        )
    }

    private fun notice(channel: String): NotificationCompat.Builder {
        val timer = context.intentTo(linkTo(Screen.TIMER))
        return NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.glyph_timer)
            .setContentIntent(
                PendingIntent.getActivity(context, 0, timer, PendingIntent.FLAG_IMMUTABLE)
            )
    }
}
