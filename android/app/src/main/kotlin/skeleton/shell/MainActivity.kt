package skeleton.shell

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import skeleton.shell.lab.LabModel
import skeleton.shell.lab.LabScreen
import uniffi.skeleton_core.Event
import uniffi.skeleton_core.LockState
import uniffi.skeleton_core.appInfo

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()
    private val lab: LabModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            var inLab by rememberSaveable { mutableStateOf(false) }
            MaterialTheme {
                Surface(Modifier.fillMaxSize()) {
                    if (inLab) {
                        LabScreen(lab, onBack = { inLab = false })
                    } else {
                        LockScreen(model, onLab = { inLab = true })
                    }
                }
            }
        }
    }
}

@Composable
private fun LockScreen(model: AppModel, onLab: () -> Unit) {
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
        OutlinedButton(onClick = onLab) { Text("Wireless lab") }
        Text(
            "${info.id} ${info.version} (${info.build})",
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
