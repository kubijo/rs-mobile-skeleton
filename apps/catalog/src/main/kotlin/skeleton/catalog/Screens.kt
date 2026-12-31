package skeleton.catalog

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import gallery.Embed
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import skeleton.core.Appearance
import skeleton.core.Lab
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.ReaderId
import skeleton.core.SettingsEvent
import skeleton.core.SignalStrength
import skeleton.core.theme
import skeleton.ui.AboutScreen
import skeleton.ui.AppLayout
import skeleton.ui.KeyModel
import skeleton.ui.KeyScreen
import skeleton.ui.LabModel
import skeleton.ui.LabPlatform
import skeleton.ui.LabScreen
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

@Embed("lab-screen")
@Composable
fun LabScene(appearance: Appearance, bluetooth: Radio, readerNear: Boolean, onAsked: () -> Unit) {
    val model = remember(bluetooth) { LabModel(Lab(), StillPlatform(bluetooth, onAsked)) }
    DisposableEffect(model) { onDispose { model.close() } }
    LaunchedEffect(model, readerNear) {
        if (!readerNear) return@LaunchedEffect
        model.refreshRadios()
        model.send(LabEvent.ScanSwitched(true))
        // Again and again, as the lab drops a reader it no longer hears.
        while (true) {
            model.send(LabEvent.ReaderSeen(DOOR, "Door", null, SignalStrength(-60)))
            delay(1.seconds)
        }
    }
    Screenful(appearance) { LabScreen(model, it) }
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

private val DOOR = ReaderId("AA:BB")

/** Has radios, and does nothing with them. */
private class StillPlatform(private val bluetooth: Radio, private val onAsked: () -> Unit) :
    LabPlatform {
    override var report: (LabEvent) -> Unit = {}

    override fun bluetooth(): Radio = bluetooth

    override fun uwb(): Radio = Radio.ON

    override fun nfc(): Radio = Radio.UNSUPPORTED

    override fun askForRadios() = onAsked()

    override fun perform(effect: LabEffect) = Unit

    override fun close() = Unit
}
