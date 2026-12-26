package skeleton.shell

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.skeleton_core.BarStyle
import uniffi.skeleton_core.Screen
import uniffi.skeleton_core.TabItem

/**
 * The bar that switches between the app's screens.
 *
 * It is built from Compose's own rows, images and text, and takes everything about its looks
 * from the core: which tabs, in what order, and one set of measurements and colours. The iOS
 * shell builds the same bar from SwiftUI's, out of the same values, which is why the two match.
 */
@Composable
fun TabBar(tabs: List<TabItem>, style: BarStyle, onSelect: (Screen) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            // The colour runs under the system's own bar; the tabs stop above it.
            .background(style.background.colour())
            .navigationBarsPadding()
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
 * The glyph Nix rendered from `assets/tabs`. Android names a resource by a number fixed when the
 * app is built, so the name the core gives cannot be looked up; a tab without a line here does
 * not compile.
 */
private fun Screen.glyph(): Int =
    when (this) {
        Screen.KEY -> R.drawable.tab_key
        Screen.LAB -> R.drawable.tab_lab
        Screen.ABOUT -> R.drawable.tab_about
    }
