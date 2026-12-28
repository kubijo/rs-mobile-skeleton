package skeleton.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Material's own for the words of a disabled control. */
private const val DISABLED_ALPHA = 0.38f

/** Things that belong together, under a title. [action] goes beside the title. */
@Composable
internal fun Section(
    title: String,
    action: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(
        Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
        color = LocalTheme.current.raised,
    ) {
        Column(Modifier.padding(16.dp), Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                action()
            }
            content()
        }
    }
}

/**
 * A switch and what it switches.
 *
 * The whole row is the control, so a finger has all of it to hit and the focus ring goes round the
 * words too.
 */
@Composable
internal fun Toggle(
    label: String,
    on: Boolean,
    enabled: Boolean = true,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier.widerBy(8.dp)
            .fillMaxWidth()
            .toggleable(
                value = on,
                interactionSource = null,
                indication = ripple(focusRingShape = MaterialTheme.shapes.small),
                enabled = enabled,
                role = Role.Switch,
                onValueChange = onChange,
            )
            .heightIn(min = 48.dp)
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, Modifier.weight(1f).alpha(if (enabled) 1f else DISABLED_ALPHA))
        Switch(checked = on, onCheckedChange = null, enabled = enabled)
    }
}

/** Reaches past the edges by [extra], so that a ring has room and the words stay in line. */
private fun Modifier.widerBy(extra: Dp): Modifier = layout { measurable, constraints ->
    val reach = extra.roundToPx()
    val placeable =
        measurable.measure(constraints.copy(maxWidth = constraints.maxWidth + 2 * reach))
    layout(placeable.width - 2 * reach, placeable.height) { placeable.place(-reach, 0) }
}
