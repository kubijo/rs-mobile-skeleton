package skeleton.ui

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import skeleton.core.Theme

/** The only colours a screen uses. */
val LocalTheme = staticCompositionLocalOf<Theme> { error("nothing around this gives it a theme") }

@Composable
internal fun Themed(theme: Theme, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalTheme provides theme) {
        MaterialTheme(colorScheme = remember(theme) { theme.forMaterial() }) {
            FocusRings(outer = theme.focused, inner = theme.background, content)
        }
    }
}

/**
 * Material's names for the same colours.
 *
 * Not built with `lightColorScheme`, which fills whatever is left out with Material's purple.
 */
internal fun Theme.forMaterial(): ColorScheme =
    ColorScheme(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = chosen,
        onPrimaryContainer = onChosen,
        inversePrimary = background,
        secondary = accent,
        onSecondary = onAccent,
        secondaryContainer = chosen,
        onSecondaryContainer = onChosen,
        tertiary = accent,
        onTertiary = onAccent,
        tertiaryContainer = chosen,
        onTertiaryContainer = onChosen,
        background = background,
        onBackground = text,
        surface = background,
        onSurface = text,
        // Not `raised`: Material finds the colour of a text by the one behind it,
        // and would take `onSurfaceVariant` for everything raised.
        surfaceVariant = background,
        onSurfaceVariant = quietText,
        surfaceTint = accent,
        inverseSurface = text,
        inverseOnSurface = background,
        error = danger,
        onError = onDanger,
        errorContainer = danger,
        onErrorContainer = onDanger,
        outline = outline,
        outlineVariant = outline,
        scrim = if (dark) background else text,
        surfaceBright = background,
        surfaceDim = raised,
        surfaceContainer = raised,
        surfaceContainerHigh = raised,
        surfaceContainerHighest = raised,
        surfaceContainerLow = raised,
        surfaceContainerLowest = background,
        primaryFixed = chosen,
        primaryFixedDim = chosen,
        onPrimaryFixed = onChosen,
        onPrimaryFixedVariant = onChosen,
        secondaryFixed = chosen,
        secondaryFixedDim = chosen,
        onSecondaryFixed = onChosen,
        onSecondaryFixedVariant = onChosen,
        tertiaryFixed = chosen,
        tertiaryFixedDim = chosen,
        onTertiaryFixed = onChosen,
        onTertiaryFixedVariant = onChosen,
    )
