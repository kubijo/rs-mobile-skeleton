package skeleton.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import skeleton.core.Appearance
import skeleton.core.Event
import skeleton.core.LockState
import skeleton.core.Screen
import skeleton.core.SettingsEvent
import skeleton.core.appInfo
import skeleton.core.labIdentifiers
import skeleton.core.theme

/** The whole app, as one view. [onLook] is told how it looks each time that changes. */
@Composable
fun App(state: AppState, onLook: (Look) -> Unit = {}) {
    val appearance = state.settings.settings.appearance
    val deviceIsDark = isSystemInDarkTheme()
    val colours = remember(appearance, deviceIsDark) { theme(appearance, deviceIsDark) }

    Themed(colours) {
        Surface(Modifier.fillMaxSize()) {
            BoxWithConstraints {
                val layout = layoutFor(maxWidth)
                // The bar of tabs is dark in either theme.
                val darkBottom = colours.dark || !layout.rail
                SideEffect { onLook(Look(appearance, colours.dark, darkBottom)) }
                Frame(state, layout)
            }
        }
    }
}

@Composable
private fun Frame(state: AppState, layout: AppLayout) {
    val shell = state.shell
    val edges =
        WindowInsetsSides.Top +
            if (layout.rail) WindowInsetsSides.Bottom + WindowInsetsSides.End
            else WindowInsetsSides.Horizontal

    Row {
        if (layout.rail) TabRail(shell.tabs, shell.style, shell::select)
        Column(Modifier.weight(1f)) {
            Box(Modifier.weight(1f).windowInsetsPadding(WindowInsets.safeDrawing.only(edges))) {
                when (shell.selected) {
                    Screen.KEY -> KeyScreen(state.key, layout)
                    Screen.LAB -> LabScreen(state.lab, layout)
                    Screen.ABOUT -> AboutScreen(state.settings, layout)
                }
            }
            if (!layout.rail) TabBar(shell.tabs, shell.style, shell::select)
        }
    }
}

@Composable
fun KeyScreen(model: KeyModel, layout: AppLayout) {
    if (layout.sideBySide) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            // Equal halves of a fixed width, so that the button
            // stays put when the words beside it change.
            Row(Modifier.width(480.dp), verticalAlignment = Alignment.CenterVertically) {
                LockStatus(model, Modifier.weight(1f))
                LockControl(model, Modifier.weight(1f))
            }
        }
    } else {
        Column(
            Modifier.fillMaxSize().padding(horizontal = layout.horizontalMargin),
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            LockStatus(model)
            LockControl(model)
        }
    }
}

@Composable
private fun LockStatus(model: KeyModel, modifier: Modifier = Modifier) {
    val info = remember { appInfo() }
    val view = model.view
    Column(
        modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(info.name, style = MaterialTheme.typography.headlineMedium)
        Text(
            if (view.lock == LockState.UNLOCKED) "Unlocked" else "Locked",
            style = MaterialTheme.typography.displaySmall,
        )
        view.relocksAfter?.let { Text("Locks again after ${it.inWholeSeconds} s") }
    }
}

@Composable
private fun LockControl(model: KeyModel, modifier: Modifier = Modifier) {
    val view = model.view
    Column(
        modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Button(onClick = { model.send(Event.ToggleRequested) }) {
            Text(if (view.lock == LockState.UNLOCKED) "Lock now" else "Unlock")
        }
        Text("Unlocks: ${view.unlockCount}")
    }
}

@Composable
fun AboutScreen(settings: SettingsModel, layout: AppLayout) {
    val info = remember { appInfo() }
    val identifiers = remember { labIdentifiers() }
    val appearance = settings.settings.appearance

    Halves(
        layout,
        header = { Text("About this app", style = MaterialTheme.typography.headlineSmall) },
        first = {
            Section(info.name) {
                Text(info.id)
                Text("Version ${info.version} (${info.build})")
            }
            Section("Wireless lab service") {
                Text(identifiers.service.toString(), style = MaterialTheme.typography.bodySmall)
            }
        },
        second = {
            Section("Appearance: ${appearance.words()}") {
                Segments(Appearance.entries, appearance, { it.words() }) {
                    settings.send(SettingsEvent.AppearanceChosen(it))
                }
            }
        },
    )
}

private fun Appearance.words(): String =
    when (this) {
        Appearance.AUTO -> "Auto"
        Appearance.LIGHT -> "Light"
        Appearance.DARK -> "Dark"
    }
