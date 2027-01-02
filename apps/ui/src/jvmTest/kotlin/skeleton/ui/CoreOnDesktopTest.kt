package skeleton.ui

import androidx.compose.ui.graphics.Color
import kotlin.test.Test
import kotlin.test.assertEquals
import skeleton.core.Appearance
import skeleton.core.Screen
import skeleton.core.ScreenLink
import skeleton.core.SettingsEvent
import skeleton.core.shortcuts
import skeleton.core.theme

/** The Rust core, called through the generated bindings, which the apps' builds only compile. */
class CoreOnDesktopTest {
    @Test
    fun everyShortcutOpensItsScreen() {
        val shell = ShellModel()
        val opened =
            shortcuts().map { shortcut ->
                shell.open(shortcut.link)
                shell.selected
            }
        assertEquals(Screen.entries.toList(), opened)

        val last = shell.selected
        shell.open(ScreenLink("https://example.com/timer"))
        assertEquals(last, shell.selected)
        shell.close()
    }

    @Test
    fun theCoresColoursAreComposesOwn() {
        val bar = theme(Appearance.LIGHT, deviceIsDark = false).bar
        assertEquals(Color(0xFF1F2937), bar.background)
        assertEquals(Color(0xFFFBBF24), bar.selected)
    }

    @Test
    fun aChosenThemeIsThereAfterARestart() {
        val store = MemoryStore()
        SettingsModel(store).send(SettingsEvent.AppearanceChosen(Appearance.DARK))
        assertEquals(Appearance.DARK, SettingsModel(store).settings.appearance)
    }
}
