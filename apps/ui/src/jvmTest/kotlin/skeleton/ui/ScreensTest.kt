package skeleton.ui

import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.unit.dp
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import org.jetbrains.skia.impl.use
import skeleton.core.Appearance
import skeleton.core.Screen

// The screens on one device, as someone sees them and moves through them.
abstract class ScreensTest internal constructor(private val device: Device) {
    // Leaves a picture of each in `build/screens`,
    // to be looked at without a device.
    @Test
    fun everyScreenIsDrawn() {
        val directory = File("build/screens").apply { mkdirs() }
        everywhere { screen, theme ->
            Stage(device, screen, theme).use { stage ->
                val name = "$device-$screen-$theme.png".lowercase()
                val png = stage.picture().use { it.encodeToData()?.bytes }
                File(directory, name).writeBytes(checkNotNull(png) { "$name is not a picture" })
            }
        }
    }

    @Test
    fun noWordsAreCutOff() {
        for (screen in Screen.entries) {
            Stage(device, screen, Appearance.LIGHT).use { stage ->
                assertEquals(emptyList(), stage.cutOff().map { it.words() }, "$screen")
            }
        }
    }

    @Test
    fun whateverHasTheFocusShowsIt() {
        val faint = mutableListOf<String>()
        everywhere { screen, theme ->
            Stage(device, screen, theme).use { stage ->
                for (control in stage.focusables().map { it.id }) {
                    stage.focus(control).use { with ->
                        val node = checkNotNull(stage.focused())
                        val bounds = node.boundsInRoot
                        val line = stage.unfocus().use { lineBetween(it, with, bounds) }
                        if (line < 1.dp) faint += "$screen, $theme, ${node.words()}: $line"
                    }
                }
            }
        }
        assertTrue(faint.isEmpty(), "the focus cannot be seen on:\n" + faint.joinToString("\n"))
    }

    @Test
    fun arrowsReachEverythingAndFindTheWayBack() {
        for (screen in Screen.entries) {
            Stage(device, screen, Appearance.LIGHT).use { stage ->
                val controls = stage.focusables().associate { it.id to it.words() }
                val steps = controls.keys.associateWith { from -> stage.stepsFrom(from) }
                val start = controls.keys.first()
                val unreached = (controls - reachable(start, steps)).values
                val stranded = controls.filterKeys { start !in reachable(it, steps) }.values
                assertEquals(emptyList(), unreached.toList(), "$screen: no way to")
                assertEquals(emptyList(), stranded.toList(), "$screen: no way back from")
            }
        }
    }

    @Test
    fun arrowsEnterTheTabsAtTheSelectedOne() {
        for (screen in Screen.entries) {
            Stage(device, screen, Appearance.LIGHT).use { stage ->
                val tabs = stage.tabs().associate { it.id to it.isSelected() }
                val others = stage.focusables().map { it.id } - tabs.keys
                val entered = others.flatMap { stage.stepsFrom(it) }.filter { it in tabs }.toSet()
                assertEquals(tabs.filterValues { it }.keys, entered, "$screen")
            }
        }
    }

    private fun Stage.stepsFrom(control: Int): List<Int> =
        listOf(FocusDirection.Up, FocusDirection.Down, FocusDirection.Left, FocusDirection.Right)
            .mapNotNull { arrow ->
                focus(control).close()
                move(arrow)
            }

    private fun reachable(from: Int, steps: Map<Int, List<Int>>): Set<Int> {
        val seen = mutableSetOf(from)
        val open = ArrayDeque(seen)
        while (open.isNotEmpty()) {
            steps[open.removeFirst()].orEmpty().filter(seen::add).forEach(open::add)
        }
        return seen
    }

    private fun everywhere(check: (Screen, Appearance) -> Unit) {
        for (screen in Screen.entries) {
            for (theme in listOf(Appearance.LIGHT, Appearance.DARK)) check(screen, theme)
        }
    }
}

// Gradle runs test classes side by side, and tests within one in turn.
class SmallPhoneScreensTest : ScreensTest(Device.SMALL_PHONE)

class PhoneScreensTest : ScreensTest(Device.PHONE)

class PhoneOnItsSideScreensTest : ScreensTest(Device.PHONE_ON_ITS_SIDE)

class TabletUprightScreensTest : ScreensTest(Device.TABLET_UPRIGHT)

class TelevisionScreensTest : ScreensTest(Device.TELEVISION)

class LayoutTest {
    @Test
    fun theWidthDecides() {
        val layouts = Device.entries.associateWith { layoutFor(it.width) }
        assertEquals(
            mapOf(
                Device.SMALL_PHONE to AppLayout.COMPACT,
                Device.PHONE to AppLayout.COMPACT,
                Device.PHONE_ON_ITS_SIDE to AppLayout.EXPANDED,
                Device.TABLET_UPRIGHT to AppLayout.MEDIUM,
                Device.TELEVISION to AppLayout.EXPANDED,
            ),
            layouts,
        )
    }
}
