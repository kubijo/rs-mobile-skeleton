import SwiftUI

/// The wireless lab: switches that start each exchange, and readouts of what the radios report.
struct LabScreen: View {
    let model: LabModel

    @State private var passphrase = ""

    var body: some View {
        let view = model.view

        List {
            Section {
                Text("Granted: \(view.granted)   Refused: \(view.refused)")
            }
            Section("Bluetooth: \(words(view.bluetooth))") {
                Toggle("Scan for readers", isOn: binding(view.scanning) { .scanSwitched(on: $0) })
                Picker("Connect", selection: binding(view.trigger) { .triggerChosen(trigger: $0) }) {
                    Text("On tap").tag(Trigger.manual)
                    Text("In range").tag(Trigger.held)
                    Text("When near").tag(Trigger.near)
                }
                .pickerStyle(.segmented)
                if view.readers.isEmpty {
                    Text("No readers heard.")
                }
                ForEach(view.readers, id: \.reader) { reader in
                    ReaderRow(reader: reader, send: model.send)
                }
            }
            Section("Motion: \(view.moving ? "moving" : "still")") {
                Text(
                    String(
                        format: "acceleration %.2f g   rotation %.2f rad/s",
                        view.acceleration, view.rotation
                    )
                )
                Toggle(
                    "Near also needs motion",
                    isOn: binding(view.motionGate) { .motionGateSwitched(on: $0) }
                )
            }
            Section("NFC: \(words(view.nfc))") {
                Toggle("Act as a card", isOn: binding(view.cardOn) { .cardSwitched(on: $0) })
                Text("Commands answered: \(view.cardCommands)")
            }
            Section("Credential: \(view.credential)") {
                HStack {
                    TextField("Passphrase", text: $passphrase)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Use") { model.send(.passphraseEntered(passphrase: passphrase)) }
                        .disabled(passphrase.isEmpty)
                }
                Toggle("Present a forged key", isOn: binding(view.forged) { .forgedSwitched(on: $0) })
            }
            Section("Log") {
                Button("Clear log") { model.send(.logCleared) }
                ForEach(Array(view.log.suffix(30).enumerated()), id: \.offset) { _, line in
                    Text(line)
                        .font(.caption.monospaced())
                }
            }
        }
        .navigationTitle("Wireless lab")
        .onAppear { model.start() }
    }

    /// A control shows the core's value and reports a change as an event, never keeping its own.
    private func binding<Value>(_ value: Value, _ event: @escaping (Value) -> LabEvent) -> Binding<Value> {
        Binding(get: { value }, set: { model.send(event($0)) })
    }

    private func words(_ radio: Radio) -> String {
        switch radio {
        case .unknown: "not checked yet"
        case .unsupported: "not available on this phone"
        case .unauthorized: "not allowed; see Settings"
        case .off: "switched off"
        case .on: "on"
        }
    }
}

private struct ReaderRow: View {
    let reader: ReaderView
    let send: (LabEvent) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(reader.name)
                .font(.headline)
            Text("\(reader.rssi) dBm (avg \(reader.smoothed))  \(trend)  \(link)")
                .font(.subheadline)
            if let verdict = reader.verdict {
                Text("Last verdict: \(verdict)")
                    .font(.subheadline)
            }
            if reader.link == .seen {
                Button("Authenticate") { send(.authenticateTapped(reader: reader.reader)) }
                    .buttonStyle(.borderedProminent)
            } else {
                Button("Disconnect") { send(.disconnectTapped(reader: reader.reader)) }
                    .buttonStyle(.bordered)
            }
        }
    }

    private var trend: String {
        switch reader.trend {
        case .approaching: "approaching"
        case .steady: "steady"
        case .leaving: "leaving"
        }
    }

    private var link: String {
        switch reader.link {
        case .seen: "seen"
        case .connecting: "connecting"
        case .connected: "connected"
        case .answered: "answered"
        }
    }
}
