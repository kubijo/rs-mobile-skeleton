package skeleton.shell

import android.app.Application
import android.content.Context
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.lifecycle.AndroidViewModel
import skeleton.shell.lab.AndroidLabPlatform
import skeleton.shell.lab.LabHub
import skeleton.ui.App
import skeleton.ui.AppState
import skeleton.ui.SettingsStore

/**
 * The settings' text in the app's private preferences, which is where Android keeps small things.
 */
private class AndroidSettingsStore(context: Context) : SettingsStore {
    private val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    override fun load(): String? = preferences.getString(KEY, null)

    override fun save(text: String) = preferences.edit().putString(KEY, text).apply()

    private companion object {
        const val KEY = "settings"
    }
}

/**
 * Keeps the app's state across everything Android does to an activity: turning the phone makes a
 * new activity, and this hands it the same state.
 */
class AppHolder(application: Application) : AndroidViewModel(application) {
    val platform = AndroidLabPlatform(application)
    val state = AppState(platform, AndroidSettingsStore(application), LabHub.lab)

    init {
        LabHub.screen = state.lab::show
    }

    override fun onCleared() {
        super.onCleared()
        LabHub.screen = null
        state.close()
    }
}

/**
 * All of Android's half: put the shared view on screen, and lend it the two things only an activity
 * can do, which are to ask the person for a permission and to colour the system's bars.
 */
class MainActivity : ComponentActivity() {
    private val holder: AppHolder by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        val ask =
            registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
                holder.platform.permissionsAnswered()
            }
        holder.platform.askForPermissions = { ask.launch(it.toTypedArray()) }

        setContent { App(holder.state) { _, dark -> colourBars(dark) } }
    }

    /**
     * The view draws under the system's bars, so the clock and the buttons drawn over it have to
     * contrast with it: with the screen at the top, and with the tab bar, always dark, below.
     */
    private fun colourBars(dark: Boolean) {
        val overDark = SystemBarStyle.dark(Color.TRANSPARENT)
        val overLight = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
        enableEdgeToEdge(
            statusBarStyle = if (dark) overDark else overLight,
            navigationBarStyle = overDark,
        )
    }

    override fun onDestroy() {
        holder.platform.askForPermissions = null
        super.onDestroy()
    }
}
