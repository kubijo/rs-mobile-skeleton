package skeleton.catalog

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import gallery.Embed
import skeleton.core.Appearance
import skeleton.core.Screen
import skeleton.core.Shell
import skeleton.core.barStyle
import skeleton.core.theme
import skeleton.ui.TabBar
import skeleton.ui.Themed
import skeleton.ui.Toggle

@Embed("toggle")
@Composable
fun ToggleScene(
    appearance: Appearance,
    label: String,
    on: Boolean,
    enabled: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Themed(remember(appearance) { theme(appearance, deviceIsDark = false) }) {
        Surface(Modifier.width(320.dp)) {
            Surface(Modifier.padding(16.dp)) { Toggle(label, on, enabled, onChange) }
        }
    }
}

@Embed("tab-bar")
@Composable
fun TabBarScene(appearance: Appearance, selected: Screen, onSelect: (Screen) -> Unit) {
    val tabs = remember(selected) { Shell().use { it.select(selected) } }
    Themed(remember(appearance) { theme(appearance, deviceIsDark = false) }) {
        TabBar(tabs, remember { barStyle() }, onSelect)
    }
}
