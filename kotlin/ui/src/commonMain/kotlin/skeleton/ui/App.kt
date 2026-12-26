package skeleton.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import skeleton.core.Event
import skeleton.core.LockState
import skeleton.core.Screen
import skeleton.core.appInfo
import skeleton.core.labIdentifiers

/**
 * The whole app, as one view. Android, iOS and a desktop gallery each put this on screen and add
 * nothing of their own around it.
 */
@Composable
fun App(state: AppState) {
    MaterialTheme {
        Surface(Modifier.fillMaxSize()) {
            Column {
                Box(
                    Modifier.weight(1f)
                        .windowInsetsPadding(
                            WindowInsets.safeDrawing.only(
                                WindowInsetsSides.Top + WindowInsetsSides.Horizontal
                            )
                        )
                ) {
                    when (state.shell.selected) {
                        Screen.KEY -> KeyScreen(state.key)
                        Screen.LAB -> LabScreen(state.lab)
                        Screen.ABOUT -> AboutScreen()
                    }
                }
                TabBar(state.shell.tabs, state.shell.style, state.shell::select)
            }
        }
    }
}

/** The lock: what state it is in, and the one button that asks the core to change it. */
@Composable
fun KeyScreen(model: KeyModel) {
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
        view.relocksAfter?.let { Text("Locks again after ${it.inWholeSeconds} s") }
        Button(onClick = { model.send(Event.ToggleRequested) }) {
            Text(if (unlocked) "Lock now" else "Unlock")
        }
        Text("Unlocks: ${view.unlockCount}")
    }
}

/** What the app is, read from the core, which read it from `app.toml`. */
@Composable
fun AboutScreen() {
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
