package skeleton.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import skeleton.core.BarStyle
import skeleton.core.Screen
import skeleton.core.TabItem

/**
 * The bar that switches between the app's screens.
 *
 * The core says which tabs there are, in what order, and gives the bar's measurements and colours.
 * The glyphs are the drawings in `assets/tabs`.
 */
@Composable
fun TabBar(tabs: List<TabItem>, style: BarStyle, onSelect: (Screen) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            // The colour runs under the system's own bar; the tabs stop above it.
            .background(style.background.colour())
            .windowInsetsPadding(
                WindowInsets.safeDrawing.only(
                    WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal
                )
            )
            .height(style.height.dp)
    ) {
        tabs.forEach { tab ->
            val tint = (if (tab.selected) style.selected else style.unselected).colour()
            Column(
                modifier =
                    Modifier.weight(1f)
                        .fillMaxHeight()
                        .selectable(
                            selected = tab.selected,
                            role = Role.Tab,
                            onClick = { onSelect(tab.screen) },
                        ),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    Modifier.padding(horizontal = style.indicatorInset.dp)
                        .fillMaxWidth()
                        .height(style.indicatorHeight.dp)
                        .background(if (tab.selected) tint else Color.Transparent)
                )
                Spacer(Modifier.weight(1f))
                Icon(
                    imageVector = glyph(tab.icon),
                    // The title beside it already says what the tab is.
                    contentDescription = null,
                    modifier = Modifier.size(style.iconSize.dp),
                    tint = tint,
                )
                Spacer(Modifier.height(style.gap.dp))
                Text(tab.title, color = tint, fontSize = style.labelSize.sp)
                Spacer(Modifier.weight(1f))
            }
        }
    }
}

/** The core's `0xAARRGGBB`. */
private fun UInt.colour(): Color = Color(toInt())

/** One shape of a glyph: an outline in SVG's path notation, and how to paint it. */
internal class GlyphShape(
    val path: String,
    val filled: Boolean,
    val evenOdd: Boolean,
    val strokeWidth: Float,
    val roundCaps: Boolean,
)

/** A glyph as it was drawn: the size of its canvas and the shapes on it. */
internal class GlyphData(val width: Float, val height: Float, val shapes: List<GlyphShape>)

/**
 * The glyphs by the names the core gives its tabs. `tabGlyphData` is the drawings in `assets/tabs`,
 * written out as Kotlin by Nix; a test in the core holds every screen to having one.
 */
private val glyphs: Map<String, ImageVector> by lazy {
    tabGlyphData.mapValues { (_, glyph) -> glyph.vector() }
}

private fun glyph(name: String): ImageVector =
    glyphs[name] ?: error("no drawing in assets/tabs for the tab glyph `$name`")

private fun GlyphData.vector(): ImageVector =
    ImageVector.Builder(
            defaultWidth = width.dp,
            defaultHeight = height.dp,
            viewportWidth = width,
            viewportHeight = height,
        )
        .apply {
            shapes.forEach { shape ->
                // Any colour will do: the bar tints the whole glyph.
                val ink = SolidColor(Color.Black)
                addPath(
                    pathData = addPathNodes(shape.path),
                    pathFillType =
                        if (shape.evenOdd) PathFillType.EvenOdd else PathFillType.NonZero,
                    fill = if (shape.filled) ink else null,
                    stroke = if (shape.strokeWidth > 0f) ink else null,
                    strokeLineWidth = shape.strokeWidth,
                    strokeLineCap = if (shape.roundCaps) StrokeCap.Round else StrokeCap.Butt,
                )
            }
        }
        .build()
