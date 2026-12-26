package skeleton.shell

import android.app.Application
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.lifecycle.AndroidViewModel
import skeleton.shell.lab.AndroidLabPlatform
import skeleton.shell.lab.LabHub
import skeleton.ui.App
import skeleton.ui.AppState

/**
 * Keeps the app's state across everything Android does to an activity: turning the phone makes a
 * new activity, and this hands it the same state.
 */
class AppHolder(application: Application) : AndroidViewModel(application) {
    val platform = AndroidLabPlatform(application)
    val state = AppState(platform, LabHub.lab)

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
 * All of Android's half: put the shared view on screen, and lend it the one thing only an activity
 * can do, which is ask the person for a permission.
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

        setContent { App(holder.state) }
    }

    override fun onDestroy() {
        holder.platform.askForPermissions = null
        super.onDestroy()
    }
}
