package skeleton.shell

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.widget.RemoteViews
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.Button
import androidx.glance.ButtonDefaults
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.LocalContext
import androidx.glance.action.clickable
import androidx.glance.appwidget.AndroidRemoteViews
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.action.actionSendBroadcast
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Column
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.wrapContentSize
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import kotlin.time.Clock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import skeleton.core.Appearance
import skeleton.core.Colour
import skeleton.core.FocusView
import skeleton.core.Screen
import skeleton.core.Session
import skeleton.core.Theme
import skeleton.core.focusAhead
import skeleton.core.linkTo
import skeleton.core.theme

class TimerWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget = TimerWidget()
}

/** The timer on the home screen. */
class TimerWidget : GlanceAppWidget() {
    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val app = context.applicationContext as ShellApplication
        // Glance draws on a thread of its own, and the state belongs to the main one.
        val state = withContext(Dispatchers.Main) { app.state }
        provideContent { Timer(state.timer.view, state.settings.settings.appearance) }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        val app = context.applicationContext as ShellApplication
        val untouched = focusAhead(stored = null, app.platform.now()).first().view
        provideContent { Timer(untouched, Appearance.AUTO) }
    }
}

/** Shows the widget as it is in the list that people pick widgets from. */
// Android takes only so many an hour. One it refuses would be the same as the one it has.
@SuppressLint("CheckResult")
@RequiresApi(Build.VERSION_CODES.VANILLA_ICE_CREAM)
internal suspend fun Context.publishWidgetPreview() {
    GlanceAppWidgetManager(this).setWidgetPreviews(TimerWidgetReceiver::class)
}

/** From Android 12 on, a widget follows the device between light and dark without being redrawn. */
private class WidgetColours(appearance: Appearance) {
    val day = theme(appearance, deviceIsDark = false)
    val night = theme(appearance, deviceIsDark = true)

    fun of(purpose: (Theme) -> Colour): ColorProvider = ColorProvider(purpose(day), purpose(night))
}

@Composable
private fun Timer(view: FocusView, appearance: Appearance) {
    val context = LocalContext.current
    val colours = WidgetColours(appearance)
    Column(
        GlanceModifier.fillMaxSize()
            .appWidgetBackground()
            .background(colours.of { it.raised })
            .padding(12.dp)
            .clickable(actionStartActivity(context.intentTo(linkTo(Screen.TIMER)))),
        verticalAlignment = Alignment.CenterVertically,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        val text = colours.of { it.text }
        Text(view.today, style = TextStyle(text, fontSize = 14.sp))
        when (val session = view.session) {
            null -> {
                val next = view.lengths.first { it.chosen }.title
                Text(next, style = TextStyle(text, fontSize = 36.sp))
            }
            else -> Countdown(session, colours)
        }
        Spacer(GlanceModifier.height(8.dp))
        Button(
            view.action,
            onClick =
                actionSendBroadcast(
                    if (view.session == null) context.startIntent() else context.stopIntent()
                ),
            colors =
                ButtonDefaults.buttonColors(
                    backgroundColor = colours.of { it.accent },
                    contentColor = colours.of { it.onAccent },
                ),
        )
    }
}

@Composable
private fun Countdown(session: Session, colours: WidgetColours) {
    val context = LocalContext.current
    val left = (session.ends - Clock.System.now()).inWholeMilliseconds
    val views = RemoteViews(context.packageName, R.layout.countdown)
    views.setChronometer(R.id.countdown, SystemClock.elapsedRealtime() + left, null, true)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        val day = colours.day.text.toArgb()
        val night = colours.night.text.toArgb()
        views.setColorInt(R.id.countdown, "setTextColor", day, night)
    } else {
        val now = colours.of { it.text }.getColor(context)
        views.setTextColor(R.id.countdown, now.toArgb())
    }
    // Without a size, Glance 1.2.0 stretches it over the button: its glance_frame.xml fills.
    AndroidRemoteViews(views, GlanceModifier.wrapContentSize())
}
