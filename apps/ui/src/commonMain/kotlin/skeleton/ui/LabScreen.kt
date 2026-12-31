package skeleton.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import skeleton.core.Attempt
import skeleton.core.LabEvent
import skeleton.core.LabView
import skeleton.core.Link
import skeleton.core.Passphrase
import skeleton.core.Radio
import skeleton.core.ReaderView
import skeleton.core.Trigger

private const val LOG_LINES_SHOWN = 30

@Composable
fun LabScreen(model: LabModel, layout: AppLayout) {
    val view = model.view
    LaunchedEffect(model) { model.refreshRadios() }
    LaunchedEffect(model, view.scanning) {
        while (model.view.scanning) {
            delay(1.seconds)
            model.tick()
        }
    }
    // Held above what the layout moves around,
    // so that resizing a window does not clear it.
    var passphrase by remember { mutableStateOf("") }

    Halves(
        layout,
        header = {
            FlowRow(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Wireless lab", style = MaterialTheme.typography.headlineSmall)
                Text("Granted: ${view.granted}   Refused: ${view.refused}")
            }
        },
        first = {
            Bluetooth(view, model)
            Ultrawideband(view, model)
            Section("Motion: ${if (view.moving) "moving" else "still"}") {
                Text(
                    "acceleration ${view.acceleration.words()}   " +
                        "rotation ${view.rotation.words()}"
                )
                Toggle("Near also needs motion", view.motionGate) {
                    model.send(LabEvent.MotionGateSwitched(it))
                }
            }
            Section("NFC: ${view.nfc.words()}") {
                Text("Commands answered: ${view.cardCommands}")
                Toggle("Act as a card", view.cardOn) { model.send(LabEvent.CardSwitched(it)) }
            }
        },
        second = {
            Credential(view, passphrase, { passphrase = it }, model::send)
            Log(view.log) { model.send(LabEvent.LogCleared) }
        },
    )
}

@Composable
private fun Bluetooth(view: LabView, model: LabModel) {
    Section("Bluetooth: ${view.bluetooth.words()}") {
        if (view.bluetooth == Radio.UNAUTHORIZED) {
            Button(onClick = model::askForRadios) { Text("Allow Bluetooth") }
        }
        // Unknown is also what iOS reports while it is still asking for the permission.
        val allowed = view.bluetooth != Radio.UNAUTHORIZED && view.bluetooth != Radio.UNKNOWN
        Toggle("Scan for readers", view.scanning, enabled = allowed) {
            model.send(LabEvent.ScanSwitched(it))
        }
        Text("Connect:")
        Segments(Trigger.entries, view.trigger, { it.words() }) {
            model.send(LabEvent.TriggerChosen(it))
        }
        if (view.readers.isEmpty()) Text("No readers heard.")
        view.readers.forEach { reader -> Reader(reader, model::send) }
    }
}

@Composable
private fun Ultrawideband(view: LabView, model: LabModel) {
    Section("Ultra-wideband: ${view.uwb.words()}") {
        if (view.uwb == Radio.UNAUTHORIZED) {
            Button(onClick = model::askForRadios) { Text("Allow ranging") }
        }
        Text("Measures the distance to a connected reader that has the radio too.")
    }
}

@Composable
private fun Reader(reader: ReaderView, send: (LabEvent) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text("${reader.name}  ${reader.reader.text}", style = MaterialTheme.typography.bodyLarge)
        Text(
            "${reader.rssi.words()} (avg ${reader.smoothed.dbm})  " +
                "${reader.trend.name.lowercase()}  ${reader.link.name.lowercase()}"
        )
        reader.attempt?.let { Connecting(it) }
        reader.verdict?.let { Text("Last verdict: $it") }
        reader.failure?.let { Text("Could not connect: $it") }
        reader.ranging.words(reader.distance)?.let { Text("Distance: $it") }
        if (reader.link == Link.SEEN) {
            Button(onClick = { send(LabEvent.AuthenticateTapped(reader.reader)) }) {
                Text("Authenticate")
            }
        } else {
            OutlinedButton(onClick = { send(LabEvent.DisconnectTapped(reader.reader)) }) {
                Text("Disconnect")
            }
        }
    }
}

@Composable
private fun Connecting(attempt: Attempt) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
        Text("Connecting, try ${attempt.number} of ${attempt.limit}")
    }
}

@Composable
private fun Credential(
    view: LabView,
    passphrase: String,
    onPassphrase: (String) -> Unit,
    send: (LabEvent) -> Unit,
) {
    Section("Credential: ${view.credential}") {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = passphrase,
                onValueChange = onPassphrase,
                label = { Text("Passphrase") },
                singleLine = true,
                modifier = Modifier.weight(1f),
                // It marks its focus with its border instead of a ring.
                colors =
                    OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = LocalTheme.current.focused
                    ),
            )
            Button(
                onClick = { send(LabEvent.PassphraseEntered(Passphrase(passphrase))) },
                enabled = passphrase.isNotEmpty(),
            ) {
                Text("Use")
            }
        }
        Toggle("Present a forged key", view.forged) { send(LabEvent.ForgedSwitched(it)) }
    }
}

/** The latest line comes first, as a remote control cannot scroll down to it. */
@Composable
private fun Log(lines: List<String>, onClear: () -> Unit) {
    Section("Log", action = { OutlinedButton(onClick = onClear) { Text("Clear log") } }) {
        lines.takeLast(LOG_LINES_SHOWN).asReversed().forEach { line ->
            Text(
                line,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}
