package skeleton.catalog

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import gallery.Embed
import skeleton.core.Appearance
import skeleton.core.SettingsEvent
import skeleton.core.theme
import skeleton.ui.AboutScreen
import skeleton.ui.AppLayout
import skeleton.ui.KeyModel
import skeleton.ui.KeyScreen
import skeleton.ui.MemorySettingsStore
import skeleton.ui.SettingsModel
import skeleton.ui.Themed
import skeleton.ui.layoutFor

@Embed("key-screen")
@Composable
fun KeyScene(appearance: Appearance) {
    // Compose's own scope, so that the lock closes by the scene's clock.
    val scope = rememberCoroutineScope()
    val model = remember { KeyModel(scope) }
    DisposableEffect(model) { onDispose { model.close() } }
    Screenful(appearance) { KeyScreen(model, it) }
}

/** Shows the appearance chosen on it, starting from [appearance]. */
@Embed("about-screen")
@Composable
fun AboutScene(appearance: Appearance) {
    val model =
        remember(appearance) {
            SettingsModel(MemorySettingsStore()).apply {
                send(SettingsEvent.AppearanceChosen(appearance))
            }
        }
    DisposableEffect(model) { onDispose { model.close() } }
    Screenful(model.settings.appearance) { AboutScreen(model, it) }
}

@Composable
private fun Screenful(appearance: Appearance, screen: @Composable (AppLayout) -> Unit) {
    val colours = remember(appearance) { theme(appearance, deviceIsDark = false) }
    Themed(colours) {
        Surface(Modifier.fillMaxSize()) { BoxWithConstraints { screen(layoutFor(maxWidth)) } }
    }
}
