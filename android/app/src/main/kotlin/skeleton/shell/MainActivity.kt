package skeleton.shell

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import skeleton.shell.lab.LabModel
import skeleton.shell.lab.LabScreen
import uniffi.skeleton_core.Event
import uniffi.skeleton_core.LockState
import uniffi.skeleton_core.Screen
import uniffi.skeleton_core.Shell
import uniffi.skeleton_core.TabItem
import uniffi.skeleton_core.appInfo
import uniffi.skeleton_core.barStyle
import uniffi.skeleton_core.labIdentifiers

/** The app's frame: the core says which screens there are and which one is showing. */
class ShellModel : ViewModel() {
    private val shell = Shell()

    val style = barStyle()

    var tabs: List<TabItem> by mutableStateOf(shell.tabs())
        private set

    val selected: Screen
        get() = tabs.first { it.selected }.screen

    fun select(screen: Screen) {
        tabs = shell.select(screen)
    }
}

class MainActivity : ComponentActivity() {
    private val shell: ShellModel by viewModels()
    private val model: AppModel by viewModels()
    private val lab: LabModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface(Modifier.fillMaxSize()) {
                    Column {
                        Box(Modifier.weight(1f).statusBarsPadding()) {
                            when (shell.selected) {
                                Screen.KEY -> LockScreen(model)
                                Screen.LAB -> LabScreen(lab)
                                Screen.ABOUT -> AboutScreen()
                            }
                        }
                        TabBar(shell.tabs, shell.style, shell::select)
                    }
                }
            }
        }
    }
}

@Composable
private fun LockScreen(model: AppModel) {
    val info = remember { appInfo() }
    val view = model.view
    val unlocked = view.lock == LockState.UNLOCKED

    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(info.name, style = MaterialTheme.typography.headlineMedium)
        Text(if (unlocked) "Unlocked" else "Locked", style = MaterialTheme.typography.displaySmall)
        view.relocksAfter?.let { Text("Locks again after ${it.seconds} s") }
        Button(onClick = { model.send(Event.ToggleRequested) }) {
            Text(if (unlocked) "Lock now" else "Unlock")
        }
        Text("Unlocks: ${view.unlockCount}")
    }
}

@Composable
private fun AboutScreen() {
    val info = remember { appInfo() }
    val identifiers = remember { labIdentifiers() }

    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("About this app", style = MaterialTheme.typography.headlineSmall)
        Text(info.name, style = MaterialTheme.typography.titleMedium)
        Text(info.id)
        Text("Version ${info.version} (${info.build})")
        Text("Wireless lab service", style = MaterialTheme.typography.titleMedium)
        Text(identifiers.service, style = MaterialTheme.typography.bodySmall)
    }
}
