package skeleton.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
import kotlin.math.abs
import kotlin.math.roundToInt
import skeleton.core.LabEvent
import skeleton.core.LabView
import skeleton.core.Link
import skeleton.core.Radio
import skeleton.core.Ranging
import skeleton.core.ReaderView
import skeleton.core.Trigger

private const val LOG_LINES_SHOWN = 30

/** The wireless lab: switches that start each exchange, and readouts of what the radios report. */
@Composable
fun LabScreen(model: LabModel) {
    val view = model.view
    LaunchedEffect(Unit) { model.refreshRadios() }

    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Wireless lab", style = MaterialTheme.typography.headlineSmall)
        Text("Granted: ${view.granted}   Refused: ${view.refused}")

        Section("Bluetooth: ${view.bluetooth.words()}")
        if (view.bluetooth == Radio.UNAUTHORIZED) {
            Button(onClick = model::askForRadios) { Text("Allow Bluetooth") }
        }
        Toggle("Scan for readers", view.scanning) { model.send(LabEvent.ScanSwitched(it)) }
        Triggers(view.trigger) { model.send(LabEvent.TriggerChosen(it)) }
        if (view.readers.isEmpty()) Text("No readers heard.")
        view.readers.forEach { reader -> Reader(reader, model::send) }

        Section("Ultra-wideband: ${view.uwb.words()}")
        if (view.uwb == Radio.UNAUTHORIZED) {
            Button(onClick = model::askForRadios) { Text("Allow ranging") }
        }
        Text("Measures the distance to a connected reader that has the radio too.")

        Section("Motion: ${if (view.moving) "moving" else "still"}")
        Text(
            "acceleration ${view.acceleration.hundredths()} g   " +
                "rotation ${view.rotation.hundredths()} rad/s"
        )
        Toggle("Near also needs motion", view.motionGate) {
            model.send(LabEvent.MotionGateSwitched(it))
        }

        Section("NFC: ${view.nfc.words()}")
        Toggle("Act as a card", view.cardOn) { model.send(LabEvent.CardSwitched(it)) }
        Text("Commands answered: ${view.cardCommands}")

        Credential(view, model::send)

        Section("Log")
        OutlinedButton(onClick = { model.send(LabEvent.LogCleared) }) { Text("Clear log") }
        view.log.takeLast(LOG_LINES_SHOWN).forEach { line ->
            Text(
                line,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}

@Composable
private fun Section(title: String) {
    HorizontalDivider(Modifier.padding(top = 8.dp))
    Text(title, style = MaterialTheme.typography.titleMedium)
}

@Composable
private fun Toggle(label: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(label)
        Switch(checked = on, onCheckedChange = onChange)
    }
}

@Composable
private fun Triggers(chosen: Trigger, onChoose: (Trigger) -> Unit) {
    Text("Connect:")
    Segments(Trigger.entries, chosen, { it.words() }, onChoose)
}

@Composable
private fun Reader(reader: ReaderView, send: (LabEvent) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text("${reader.name}  ${reader.reader}", style = MaterialTheme.typography.bodyLarge)
        Text(
            "${reader.rssi} dBm (avg ${reader.smoothed})  ${reader.trend.name.lowercase()}  " +
                reader.link.name.lowercase()
        )
        reader.verdict?.let { Text("Last verdict: $it") }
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
private fun Credential(view: LabView, send: (LabEvent) -> Unit) {
    var passphrase by remember { mutableStateOf("") }
    Section("Credential: ${view.credential}")
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        OutlinedTextField(
            value = passphrase,
            onValueChange = { passphrase = it },
            label = { Text("Passphrase") },
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        Button(
            onClick = { send(LabEvent.PassphraseEntered(passphrase)) },
            enabled = passphrase.isNotEmpty(),
        ) {
            Text("Use")
        }
    }
    Toggle("Present a forged key", view.forged) { send(LabEvent.ForgedSwitched(it)) }
}

private const val HUNDRED = 100

/** A number to two decimal places. Shared Kotlin has no `String.format`. */
private fun Float.hundredths(): String {
    val scaled = (abs(this) * HUNDRED).roundToInt()
    val sign = if (this < 0 && scaled != 0) "-" else ""
    return "$sign${scaled / HUNDRED}.${(scaled % HUNDRED).toString().padStart(2, '0')}"
}

private fun Radio.words(): String =
    when (this) {
        Radio.UNKNOWN -> "not checked yet"
        Radio.UNSUPPORTED -> "not available on this phone"
        Radio.UNAUTHORIZED -> "not allowed yet"
        Radio.OFF -> "switched off"
        Radio.ON -> "on"
    }

/** Where ranging with a reader stands, or nothing when it was never asked for. */
private fun Ranging.words(centimetres: UInt?): String? =
    when (this) {
        Ranging.OFF -> null
        Ranging.ASKED -> "asked the reader"
        Ranging.STARTING -> "waiting for the first measurement"
        Ranging.MEASURING -> centimetres?.metres() ?: "measuring"
        Ranging.REFUSED -> "not measured"
    }

/** Centimetres as metres to two decimal places. */
private fun UInt.metres(): String {
    val whole = this / HUNDRED.toUInt()
    val rest = (this % HUNDRED.toUInt()).toString().padStart(2, '0')
    return "$whole.$rest m"
}

private fun Trigger.words(): String =
    when (this) {
        Trigger.MANUAL -> "On tap"
        Trigger.HELD -> "In range"
        Trigger.NEAR -> "When near"
    }
