package skeleton.shell

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.createBitmap
import androidx.core.graphics.drawable.IconCompat
import androidx.core.net.toUri
import kotlin.math.roundToInt
import skeleton.core.Appearance
import skeleton.core.BarColours
import skeleton.core.GlyphName
import skeleton.core.ScreenLink
import skeleton.core.shortcuts
import skeleton.core.theme

/** What an adaptive icon measures, of which a launcher shows the middle 72. */
private const val ICON_DP = 108
private const val GLYPH_DP = 40

/** Shows the screen that [link] names, in the activity there is or in a new one. */
internal fun Context.intentTo(link: ScreenLink): Intent =
    Intent(Intent.ACTION_VIEW, link.text.toUri(), this, MainActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

/**
 * Fills the menu that a long press on the app's icon opens.
 *
 * At run time, as Android destroys the activities there are when it opens a shortcut from the
 * manifest.
 */
internal fun Context.publishShortcuts() {
    // The bar looks the same in either theme, so its colours hold whichever is chosen.
    val colours = theme(Appearance.AUTO, deviceIsDark = false).bar
    val entries =
        shortcuts().take(ShortcutManagerCompat.getMaxShortcutCountPerActivity(this)).map {
            ShortcutInfoCompat.Builder(this, it.link.text)
                .setShortLabel(it.title)
                .setIcon(icon(it.icon, colours))
                .setIntent(intentTo(it.link))
                .build()
        }
    ShortcutManagerCompat.setDynamicShortcuts(this, entries)
}

/** Lets a launcher put first what is used most. */
internal fun Context.reportUse(link: ScreenLink) =
    ShortcutManagerCompat.reportShortcutUsed(this, link.text)

private fun Context.icon(glyph: GlyphName, colours: BarColours): IconCompat {
    val density = resources.displayMetrics.density
    val size = (ICON_DP * density).roundToInt()
    val edge = ((ICON_DP - GLYPH_DP) / 2 * density).roundToInt()
    val drawing = checkNotNull(getDrawable(drawableOf(glyph))).mutate()
    drawing.setTint(colours.selected.toArgb())
    drawing.setBounds(edge, edge, size - edge, size - edge)

    val picture = createBitmap(size, size)
    Canvas(picture).run {
        drawColor(colours.background.toArgb())
        drawing.draw(this)
    }
    return IconCompat.createWithAdaptiveBitmap(picture)
}

// Only the core knows which glyphs there are, and it gives their names.
@SuppressLint("DiscouragedApi")
private fun Context.drawableOf(glyph: GlyphName): Int =
    resources.getIdentifier("glyph_${glyph.text}", "drawable", packageName)
