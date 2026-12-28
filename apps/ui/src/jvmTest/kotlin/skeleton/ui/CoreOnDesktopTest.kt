package skeleton.ui

import androidx.compose.ui.graphics.Color
import kotlin.test.Test
import kotlin.test.assertEquals
import skeleton.core.Appearance
import skeleton.core.Core
import skeleton.core.Event
import skeleton.core.LockState
import skeleton.core.SettingsEvent
import skeleton.core.theme

/** The Rust core, called through the generated bindings, which the apps' builds only compile. */
class CoreOnDesktopTest {
    @Test
    fun theLockOpensThroughTheBindings() {
        val core = Core()
        assertEquals(LockState.LOCKED, core.view().lock)
        assertEquals(LockState.UNLOCKED, core.handle(Event.ToggleRequested).view.lock)
        core.close()
    }

    @Test
    fun theCoresColoursAreComposesOwn() {
        val bar = theme(Appearance.LIGHT, deviceIsDark = false).bar
        assertEquals(Color(0xFF1F2937), bar.background)
        assertEquals(Color(0xFFFBBF24), bar.selected)
    }

    @Test
    fun aChosenThemeIsThereAfterARestart() {
        val store = MemorySettingsStore()
        SettingsModel(store).send(SettingsEvent.AppearanceChosen(Appearance.DARK))
        assertEquals(Appearance.DARK, SettingsModel(store).settings.appearance)
    }
}
