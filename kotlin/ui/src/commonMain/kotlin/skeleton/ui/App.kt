package skeleton.ui

import androidx.compose.foundation.isSystemInDarkTheme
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
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import skeleton.core.Event
import skeleton.core.LockState
import skeleton.core.Screen
import skeleton.core.SettingsEvent
import skeleton.core.Theme
import skeleton.core.appInfo
import skeleton.core.labIdentifiers

/**
 * The whole app, as one view. Android, iOS and a desktop gallery each put this on screen and add
 * nothing of their own around it.
 *
 * [onTheme] is told which theme the person chose and whether that comes out dark right now, each
 * time either changes. A platform uses it for what lies outside the view and has to match it, such
 * as the colour of the clock and battery drawn over the top edge.
 */
@Composable
fun App(state: AppState, onTheme: (theme: Theme, dark: Boolean) -> Unit = { _, _ -> }) {
    val theme = state.settings.settings.theme
    val dark =
        when (theme) {
            Theme.AUTO -> isSystemInDarkTheme()
            Theme.LIGHT -> false
            Theme.DARK -> true
        }
    SideEffect { onTheme(theme, dark) }

    MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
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
                        Screen.ABOUT -> AboutScreen(state.settings)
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

/**
 * What the app is, read from the core, which read it from `app.toml`; and the settings, which the
 * core keeps.
 */
@Composable
fun AboutScreen(settings: SettingsModel) {
    val info = remember { appInfo() }
    val identifiers = remember { labIdentifiers() }
    val theme = settings.settings.theme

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

        Text("Appearance: ${theme.words()}", style = MaterialTheme.typography.titleMedium)
        Segments(Theme.entries, theme, { it.words() }) {
            settings.send(SettingsEvent.ThemeChosen(it))
        }
    }
}

private fun Theme.words(): String =
    when (this) {
        Theme.AUTO -> "Auto"
        Theme.LIGHT -> "Light"
        Theme.DARK -> "Dark"
    }
