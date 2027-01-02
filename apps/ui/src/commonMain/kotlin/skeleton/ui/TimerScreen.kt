package skeleton.ui

import androidx.compose.foundation.focusable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import skeleton.core.DayView
import skeleton.core.FocusEvent

@Composable
fun TimerScreen(model: TimerModel, layout: AppLayout) {
    val view = model.view
    val chosen = view.lengths.first { it.chosen }
    Halves(
        layout,
        header = { Text(view.title, style = MaterialTheme.typography.headlineSmall) },
        first = {
            Section(view.today) {
                Column(
                    Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Clock(if (view.session == null) chosen.length else model.left)
                    Button(onClick = model::act) { Text(view.action) }
                }
            }
        },
        second = {
            Section("Next session") {
                Segments(view.lengths, chosen, { it.title }) {
                    model.send(FocusEvent.LengthChosen(it.length))
                }
                Toggle("Tell me when it ends", view.announces, onChange = model::announce)
            }
        },
    )
}

@Composable
private fun Clock(time: Duration) {
    val words =
        time.startedSeconds().seconds.toComponents { minutes, seconds, _ ->
            "$minutes:${seconds.toString().padStart(2, '0')}"
        }
    // Digits of one width, or the others would shift each second.
    val digits = MaterialTheme.typography.displayLarge.copy(fontFeatureSettings = "tnum")
    Text(words, style = digits)
}

@Composable
fun HistoryScreen(model: TimerModel, layout: AppLayout) {
    val days = model.view.days
    val half = (days.size + 1) / 2
    Halves(
        layout,
        header = { Text("Finished sessions", style = MaterialTheme.typography.headlineSmall) },
        first = {
            if (days.isEmpty()) Text("None yet.")
            days.take(half).forEach { Day(it) }
        },
        second = { days.drop(half).forEach { Day(it) } },
    )
}

/** Can have the focus although it does nothing, as a remote control scrolls only by moving that. */
@Composable
private fun Day(day: DayView) {
    val interactions = remember { MutableInteractionSource() }
    val ring = ripple(focusRingShape = MaterialTheme.shapes.medium)
    Section(
        day.title,
        Modifier.indication(interactions, ring).focusable(interactionSource = interactions),
    ) {
        Text(day.summary)
    }
}
