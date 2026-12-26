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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource
import skeleton.core.BarStyle
import skeleton.core.Screen
import skeleton.core.TabItem
import skeleton.ui.res.Res
import skeleton.ui.res.tab_about
import skeleton.ui.res.tab_key
import skeleton.ui.res.tab_lab

/**
 * The bar that switches between the app's screens.
 *
 * The core says which tabs there are, in what order, and gives the bar's measurements and colours.
 * The glyphs are the ones Nix rendered from `assets/tabs`.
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
                    painter = painterResource(tab.screen.glyph()),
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

/**
 * The glyph for a screen. Resources are named when the app is built, so the name the core gives
 * cannot be looked up; a screen without a line here does not compile.
 */
private fun Screen.glyph(): DrawableResource =
    when (this) {
        Screen.KEY -> Res.drawable.tab_key
        Screen.LAB -> Res.drawable.tab_lab
        Screen.ABOUT -> Res.drawable.tab_about
    }
