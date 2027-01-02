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
import skeleton.core.SettingsEvent
import skeleton.core.theme
import skeleton.ui.AboutScreen
import skeleton.ui.AppLayout
import skeleton.ui.HistoryScreen
import skeleton.ui.MemoryStore
import skeleton.ui.PretendPlatform
import skeleton.ui.SettingsModel
import skeleton.ui.Themed
import skeleton.ui.TimerModel
import skeleton.ui.TimerScreen
import skeleton.ui.layoutFor
import skeleton.ui.sessionsBefore

private const val PAST_DAYS = 8

/** In a [hurry], ten seconds pass on the timer in each of the scene's. */
@Embed("timer-screen")
@Composable
fun TimerScene(appearance: Appearance, hurry: Boolean) {
    val platform = remember { PretendPlatform() }
    // Compose's own, so that the timer waits by the scene's clock.
    val scope = rememberCoroutineScope()
    val model = remember { TimerModel(MemoryStore(), platform, scope) }
    DisposableEffect(model) { onDispose { model.close() } }
    // Not while idle, as the gallery counts
    // a scene that waits for something as unsettled.
    LaunchedEffect(model.view.session, hurry) {
        while (model.view.session != null) {
            delay(1.seconds)
            platform.pass(if (hurry) 10.seconds else 1.seconds)
        }
    }
    Screenful(appearance) { TimerScreen(model, it) }
}

@Embed("history-screen")
@Composable
fun HistoryScene(appearance: Appearance, empty: Boolean) {
    val scope = rememberCoroutineScope()
    val model =
        remember(empty) {
            val platform = PretendPlatform()
            val store = if (empty) MemoryStore() else sessionsBefore(platform.now(), PAST_DAYS)
            TimerModel(store, platform, scope)
        }
    DisposableEffect(model) { onDispose { model.close() } }
    Screenful(appearance) { HistoryScreen(model, it) }
}

/** Shows the appearance chosen on it, starting from [appearance]. */
@Embed("about-screen")
@Composable
fun AboutScene(appearance: Appearance) {
    val model =
        remember(appearance) {
            SettingsModel(MemoryStore()).apply { send(SettingsEvent.AppearanceChosen(appearance)) }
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
