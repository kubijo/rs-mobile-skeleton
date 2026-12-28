package skeleton.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * How the app is laid out in the room it has.
 *
 * It goes by the width of the view and by nothing else. A phone on its side, a tablet, a television
 * and a resized window are all just a width here, so none of them needs a case of its own.
 */
enum class AppLayout(
    // The tabs go down the side, where a wide view
    // has room to spare and a short one has none.
    val rail: Boolean,
    // A screen's two halves go side by side.
    val sideBySide: Boolean,
    val horizontalMargin: Dp,
    val verticalMargin: Dp,
) {
    COMPACT(rail = false, sideBySide = false, horizontalMargin = 16.dp, verticalMargin = 16.dp),
    MEDIUM(rail = true, sideBySide = false, horizontalMargin = 24.dp, verticalMargin = 16.dp),

    /** Its margins are the edge Google asks apps to leave free on a television. */
    EXPANDED(rail = true, sideBySide = true, horizontalMargin = 48.dp, verticalMargin = 27.dp),
}

// Android's own window size classes change at these widths.
private val MEDIUM_FROM = 600.dp
private val EXPANDED_FROM = 840.dp

fun layoutFor(width: Dp): AppLayout =
    when {
        width < MEDIUM_FROM -> AppLayout.COMPACT
        width < EXPANDED_FROM -> AppLayout.MEDIUM
        else -> AppLayout.EXPANDED
    }

private val GAP = 12.dp

/**
 * A screen in two halves: side by side where there is room, one after the other where there is not.
 *
 * Side by side, each half scrolls on its own under a [header] that stays put, so that a long half
 * does not take the other off the screen. One after the other, everything scrolls together.
 */
@Composable
internal fun Halves(
    layout: AppLayout,
    header: @Composable ColumnScope.() -> Unit,
    first: @Composable ColumnScope.() -> Unit,
    second: @Composable ColumnScope.() -> Unit,
) {
    val spaced = Arrangement.spacedBy(GAP)
    val horizontal = Modifier.padding(horizontal = layout.horizontalMargin)
    if (layout.sideBySide) {
        Column(Modifier.fillMaxSize().padding(top = layout.verticalMargin), spaced) {
            Column(horizontal, spaced, content = header)
            Row(Modifier.weight(1f).then(horizontal), Arrangement.spacedBy(GAP * 2)) {
                listOf(first, second).forEach { half ->
                    Column(
                        Modifier.weight(1f)
                            .fillMaxHeight()
                            .verticalScroll(rememberScrollState())
                            .padding(bottom = layout.verticalMargin),
                        spaced,
                        content = half,
                    )
                }
            }
        }
    } else {
        Column(
            Modifier.fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(vertical = layout.verticalMargin)
                .then(horizontal),
            spaced,
        ) {
            header()
            first()
            second()
        }
    }
}
