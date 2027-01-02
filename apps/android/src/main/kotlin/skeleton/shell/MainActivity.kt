package skeleton.shell

import android.Manifest
import android.content.Intent
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import skeleton.core.FocusEvent
import skeleton.core.ScreenLink
import skeleton.ui.App
import skeleton.ui.Look

/** Shows the shared view, which needs an activity for the system's bars. */
class MainActivity : ComponentActivity() {
    private val app
        get() = application as ShellApplication

    private val permission =
        registerForActivityResult(RequestPermission()) { allowed ->
            app.platform.answered(allowed)
            // Shows a running session, which it could not before.
            app.state.timer.send(FocusEvent.Resumed)
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            follow(intent)
            publishShortcuts()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
                lifecycleScope.launch { publishWidgetPreview() }
            }
        }
        setContent {
            App(app.state) { look ->
                colourBars(look)
                app.platform.refresh()
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    private fun follow(intent: Intent) {
        val link = ScreenLink(intent.dataString ?: return)
        app.state.shell.open(link)
        reportUse(link)
    }

    override fun onStart() {
        super.onStart()
        // Older versions have no such dialog, only the system's settings.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            app.platform.openDialog = { permission.launch(Manifest.permission.POST_NOTIFICATIONS) }
        }
        // "Today" may be another day than when this was last in sight.
        app.state.timer.send(FocusEvent.Resumed)
    }

    override fun onStop() {
        super.onStop()
        app.platform.openDialog = null
    }

    /** The view draws under the system's bars, so the clock and the buttons have to contrast. */
    private fun colourBars(look: Look) {
        val overDark = SystemBarStyle.dark(Color.TRANSPARENT)
        val overLight = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
        enableEdgeToEdge(
            statusBarStyle = if (look.darkTop) overDark else overLight,
            navigationBarStyle = if (look.darkBottom) overDark else overLight,
        )
    }
}
