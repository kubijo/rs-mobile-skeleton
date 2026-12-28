package skeleton.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** One choice out of a few. Separate buttons would wrap on a narrow screen. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T> Segments(options: List<T>, chosen: T, label: (T) -> String, onChoose: (T) -> Unit) {
    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
        options.forEachIndexed { index, option ->
            SegmentedButton(
                selected = option == chosen,
                onClick = { onChoose(option) },
                shape = SegmentedButtonDefaults.itemShape(index, options.size),
                // Material's leaves too little room for three words on a small phone.
                contentPadding = PaddingValues(horizontal = 4.dp, vertical = 8.dp),
                // So would a tick, and the fill already marks the chosen one.
                icon = {},
            ) {
                Text(label(option), maxLines = 1)
            }
        }
    }
}
