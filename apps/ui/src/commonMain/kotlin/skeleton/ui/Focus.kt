package skeleton.ui

import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.LocalRippleThemeConfiguration
import androidx.compose.material3.RippleConfiguration
import androidx.compose.material3.RippleThemeConfiguration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.unit.dp
import skeleton.core.Colour

private val rings =
    RippleThemeConfiguration(
        RippleThemeConfiguration.Focus.InsetRing(
            outerStrokeInset = 0.dp,
            outerStrokeWidth = 3.dp,
            innerStrokeInset = 3.dp,
            innerStrokeWidth = 2.dp,
        )
    )

/**
 * Draws a ring just inside whatever has the focus in [content], which is how someone with a
 * keyboard or a remote control knows where they are.
 *
 * Material's default, a faint tint over the control, cannot be made out across a room.
 *
 * Every Material control gets it, and so does anything made `clickable`, `selectable` or
 * `toggleable`.
 *
 * With [outer] and [inner] at opposite ends of the scale, one of the two shows against any
 * control's own colour.
 */
@Composable
internal fun FocusRings(outer: Colour, inner: Colour, content: @Composable () -> Unit) {
    CompositionLocalProvider(
        LocalRippleThemeConfiguration provides rings,
        LocalRippleConfiguration provides
            RippleConfiguration(focus = RippleConfiguration.Focus.InsetRing(outer, inner)),
        content = content,
    )
}
