package skeleton.ui

import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.max
import kotlin.math.min
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import org.jetbrains.skia.Bitmap
import org.jetbrains.skia.Image
import org.jetbrains.skia.impl.use
import skeleton.core.Appearance
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.ReaderId
import skeleton.core.Screen
import skeleton.core.SettingsEvent
import skeleton.core.SignalStrength

/** The sizes of some real screens. */
internal enum class Device(val width: Dp, val height: Dp) {
    SMALL_PHONE(320.dp, 640.dp),
    PHONE(412.dp, 915.dp),
    PHONE_ON_ITS_SIDE(915.dp, 412.dp),
    TABLET_UPRIGHT(800.dp, 1280.dp),
    TELEVISION(960.dp, 540.dp),
}

private val DENSITY = Density(2f)
private val FRAME = 50.milliseconds

/** A text field's cursor blinks for ever, so waiting for stillness has to end somewhere. */
private const val FRAMES_AT_MOST = 20

/** What WCAG asks for between a control's states. */
private const val VISIBLE_CONTRAST = 3f

/** The whole app on a device's screen, drawn into memory. */
internal class Stage(
    device: Device,
    screen: Screen,
    appearance: Appearance,
    bluetooth: Radio = Radio.ON,
) : AutoCloseable {
    private val state = AppState(NotedPlatform(bluetooth), MemorySettingsStore())
    private lateinit var focus: FocusManager
    private var now = Duration.ZERO
    private val scene =
        with(DENSITY) {
            ImageComposeScene(device.width.roundToPx(), device.height.roundToPx(), this)
        }

    init {
        state.shell.select(screen)
        state.settings.send(SettingsEvent.AppearanceChosen(appearance))
        state.lab.refreshRadios()
        state.lab.send(LabEvent.ScanSwitched(true))
        state.lab.send(LabEvent.ReaderSeen(ReaderId("AA:BB"), "Door", null, SignalStrength(-60)))
        scene.setContent {
            focus = LocalFocusManager.current
            App(state)
        }
        picture().close()
    }

    /**
     * The screen once it has come to rest.
     *
     * Close it after use: its pixels are outside the Java heap, so the garbage collector lets
     * gigabytes pile up.
     */
    fun picture(): Image {
        var last = frame()
        var frames = 1
        do {
            last.close()
            last = frame()
            frames++
        } while (scene.hasInvalidations() && frames < FRAMES_AT_MOST)
        return last
    }

    private fun frame(): Image {
        Snapshot.sendApplyNotifications()
        now += FRAME
        return scene.render(now.inWholeNanoseconds)
    }

    private fun nodes(): List<SemanticsNode> =
        scene.semanticsOwners.flatMap { it.unmergedRootSemanticsNode.withDescendants() }

    fun canSwitch(label: String): Boolean {
        val switch =
            nodes().single {
                SemanticsProperties.ToggleableState in it.config && it.words() == label
            }
        return SemanticsProperties.Disabled !in switch.config
    }

    /** Goes by height only, as Compose reports every text as too wide. */
    fun cutOff(): List<SemanticsNode> =
        nodes().filter { node ->
            val layouts = mutableListOf<TextLayoutResult>()
            node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(layouts)
            layouts.any { it.didOverflowHeight }
        }

    fun focusables(): List<SemanticsNode> =
        nodes().filter { SemanticsProperties.Focused in it.config }

    fun tabs(): List<SemanticsNode> =
        focusables().filter { it.config.getOrNull(SemanticsProperties.Role) == Role.Tab }

    fun focused(): SemanticsNode? =
        focusables().firstOrNull { it.config.getOrNull(SemanticsProperties.Focused) == true }

    fun focus(id: Int): Image {
        val node = focusables().first { it.id == id }
        node.config.getOrNull(SemanticsActions.RequestFocus)?.action?.invoke()
        val picture = picture()
        check(focused()?.id == id) { "${node.words()} did not take the focus" }
        return picture
    }

    /** Returns the control that has the focus afterwards. */
    fun move(direction: FocusDirection): Int? {
        focus.moveFocus(direction)
        picture().close()
        return focused()?.id
    }

    fun unfocus(): Image {
        focus.clearFocus(force = true)
        return picture()
    }

    override fun close() {
        scene.close()
        state.close()
    }
}

private fun SemanticsNode.withDescendants(): List<SemanticsNode> =
    listOf(this) + children.flatMap { it.withDescendants() }

internal fun SemanticsNode.isSelected(): Boolean =
    config.getOrNull(SemanticsProperties.Selected) == true

/** Names a control in a failure. */
internal fun SemanticsNode.words(): String =
    withDescendants()
        .flatMap { it.config.getOrNull(SemanticsProperties.Text).orEmpty() }
        .joinToString(" ")
        .ifEmpty { "control $id" }

/** How thick a line round [bounds] the visible difference would make. */
internal fun lineBetween(before: Image, after: Image, bounds: Rect): Dp =
    Bitmap.makeFromImage(before).use { old ->
        Bitmap.makeFromImage(after).use { new -> lineBetween(old, new, bounds) }
    }

private fun lineBetween(old: Bitmap, new: Bitmap, bounds: Rect): Dp {
    var changed = 0
    for (y in max(0, bounds.top.toInt()) until min(old.height, bounds.bottom.toInt())) {
        for (x in max(0, bounds.left.toInt()) until min(old.width, bounds.right.toInt())) {
            val contrast = contrast(Color(old.getColor(x, y)), Color(new.getColor(x, y)))
            if (contrast >= VISIBLE_CONTRAST) changed++
        }
    }
    return with(DENSITY) { (changed / (2 * (bounds.width + bounds.height))).toDp() }
}

/** By WCAG's formula. */
private fun contrast(one: Color, other: Color): Float {
    if (one == other) return 1f
    val a = one.luminance()
    val b = other.luminance()
    return (max(a, b) + 0.05f) / (min(a, b) + 0.05f)
}
