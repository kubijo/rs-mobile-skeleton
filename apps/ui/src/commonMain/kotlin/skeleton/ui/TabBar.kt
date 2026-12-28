package skeleton.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import skeleton.core.BarStyle
import skeleton.core.Colour
import skeleton.core.GlyphName
import skeleton.core.Screen
import skeleton.core.TabItem

/** The tabs along the bottom of a narrow view. */
@Composable
fun TabBar(tabs: List<TabItem>, style: BarStyle, onSelect: (Screen) -> Unit) {
    val selected = remember { FocusRequester() }
    val colours = LocalTheme.current.bar
    FocusRings(outer = colours.focused, inner = colours.background) {
        Row(
            Modifier.fillMaxWidth()
                // The colour runs under the system's own bar,
                // and the tabs stop above it.
                .background(colours.background)
                .windowInsetsPadding(
                    WindowInsets.safeDrawing.only(
                        WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal
                    )
                )
                .height(style.height)
                .entersAt(selected)
        ) {
            tabs.forEach { tab ->
                val size = Modifier.weight(1f).fillMaxHeight()
                Tab(tab, style, size.entryIf(tab.selected, selected), onSelect) { mark ->
                    Box(
                        mark
                            .align(Alignment.TopCenter)
                            .padding(horizontal = style.indicatorInset)
                            .fillMaxWidth()
                            .height(style.indicatorHeight)
                    )
                }
            }
        }
    }
}

/** The same tabs down the side of a wide view. */
@Composable
fun TabRail(tabs: List<TabItem>, style: BarStyle, onSelect: (Screen) -> Unit) {
    val selected = remember { FocusRequester() }
    val colours = LocalTheme.current.bar
    FocusRings(outer = colours.focused, inner = colours.background) {
        Column(
            Modifier.fillMaxHeight()
                // The colour starts below the system's clock,
                // which is drawn to suit the screen beside it.
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                .background(colours.background)
                .windowInsetsPadding(
                    WindowInsets.safeDrawing.only(
                        WindowInsetsSides.Bottom + WindowInsetsSides.Start
                    )
                )
                .width(style.railWidth)
                .entersAt(selected),
            verticalArrangement = Arrangement.Center,
        ) {
            tabs.forEach { tab ->
                val size = Modifier.fillMaxWidth().height(style.height)
                Tab(tab, style, size.entryIf(tab.selected, selected), onSelect) { mark ->
                    Box(
                        mark
                            .align(Alignment.CenterStart)
                            .padding(vertical = style.indicatorInset)
                            .fillMaxHeight()
                            .width(style.indicatorHeight)
                    )
                }
            }
        }
    }
}

/**
 * An arrow from outside lands on the selected tab, not on the nearest.
 *
 * `Enter` stands for a request for one particular tab, which still gets that tab.
 */
private fun Modifier.entersAt(selected: FocusRequester): Modifier =
    focusProperties {
            onEnter = {
                if (requestedFocusDirection != FocusDirection.Enter) selected.requestFocus()
            }
        }
        .focusGroup()

private fun Modifier.entryIf(selected: Boolean, entry: FocusRequester): Modifier =
    if (selected) focusRequester(entry) else this

/** [mark] places the line that marks the selected tab. */
@Composable
private fun Tab(
    tab: TabItem,
    style: BarStyle,
    modifier: Modifier,
    onSelect: (Screen) -> Unit,
    mark: @Composable BoxScope.(Modifier) -> Unit,
) {
    val colours = LocalTheme.current.bar
    val tint = if (tab.selected) colours.selected else colours.unselected
    Box(
        modifier.selectable(
            selected = tab.selected,
            role = Role.Tab,
            onClick = { onSelect(tab.screen) },
        ),
        contentAlignment = Alignment.Center,
    ) {
        if (tab.selected) mark(Modifier.background(tint))
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Icon(
                imageVector = glyph(tab.icon),
                // The title already says it.
                contentDescription = null,
                modifier = Modifier.size(style.iconSize),
                tint = tint,
            )
            Spacer(Modifier.height(style.gap))
            Text(tab.title, color = tint, fontSize = style.labelSize)
        }
    }
}

/** [path] is in SVG's own notation. */
internal class GlyphShape(
    val path: String,
    val filled: Boolean,
    val evenOdd: Boolean,
    val strokeWidth: Float,
    val roundCaps: Boolean,
)

internal class GlyphData(val width: Float, val height: Float, val shapes: List<GlyphShape>)

/** The build writes `tabGlyphData` from the drawings in `assets/tabs`. */
private val glyphs: Map<GlyphName, ImageVector> by lazy {
    tabGlyphData.entries.associate { (name, glyph) -> GlyphName(name) to glyph.vector() }
}

private fun glyph(name: GlyphName): ImageVector =
    glyphs[name] ?: error("no drawing in assets/tabs for the tab glyph `${name.text}`")

private fun GlyphData.vector(): ImageVector =
    ImageVector.Builder(
            defaultWidth = width.dp,
            defaultHeight = height.dp,
            viewportWidth = width,
            viewportHeight = height,
        )
        .apply {
            shapes.forEach { shape ->
                // Any colour will do, as the bar tints the whole glyph.
                val ink = SolidColor(Colour.Black)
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
