package skeleton.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import skeleton.core.Core
import skeleton.core.Event
import skeleton.core.LockState
import skeleton.core.SettingsEvent
import skeleton.core.Theme

/**
 * The Rust core, reached from the desktop JVM through the generated bindings.
 *
 * This is the one place the build runs the bindings rather than only compiling them, and the
 * desktop is the target a component gallery shows the screens on.
 */
class CoreOnDesktopTest {
    @Test
    fun theLockOpensThroughTheBindings() {
        val core = Core()
        assertEquals(LockState.LOCKED, core.view().lock)
        assertEquals(LockState.UNLOCKED, core.handle(Event.ToggleRequested).view.lock)
        core.close()
    }

    @Test
    fun aChosenThemeIsThereAfterARestart() {
        val store = MemorySettingsStore()
        SettingsModel(store).send(SettingsEvent.ThemeChosen(Theme.DARK))
        assertEquals(Theme.DARK, SettingsModel(store).settings.theme)
    }
}
