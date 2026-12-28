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
import skeleton.ui.Look
import skeleton.ui.SettingsStore

private class AndroidSettingsStore(context: Context) : SettingsStore {
    private val preferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    override fun load(): String? = preferences.getString(KEY, null)

    override fun save(text: String) = preferences.edit().putString(KEY, text).apply()

    private companion object {
        const val KEY = "settings"
    }
}

/** Turning the phone makes a new activity, and this hands it the same state. */
class AppHolder(application: Application) : AndroidViewModel(application) {
    val platform = AndroidLabPlatform(application)
    val state = AppState(platform, AndroidSettingsStore(application), LabHub.lab)

    init {
        // The holder before this one may still be waiting to be cleared.
        // Its radios have no more say in the lab.
        LabHub.platform?.report = {}
        LabHub.platform = platform
        LabHub.screen = state.lab::show
    }

    override fun onCleared() {
        super.onCleared()
        if (LabHub.platform === platform) {
            LabHub.platform = null
            LabHub.screen = null
        }
        state.close()
    }
}

/** Shows the shared view, which needs an activity for permissions and for the system's bars. */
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

        setContent { App(holder.state, ::colourBars) }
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

    override fun onResume() {
        super.onResume()
        // Permissions can also be granted in
        // the system's settings, which tell nobody.
        holder.platform.permissionsAnswered()
        holder.platform.cardPreference.onResume(this)
    }

    override fun onPause() {
        holder.platform.cardPreference.onPause()
        super.onPause()
    }

    override fun onDestroy() {
        holder.platform.askForPermissions = null
        super.onDestroy()
    }
}
