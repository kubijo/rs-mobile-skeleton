import Foundation
import SkeletonUI

/// The phone's radios and sensors, for the shared view.
///
/// They are in Swift because Kotlin cannot call
/// Apple's card emulation; the rest is kept beside it.
///
/// Kotlin calls every method on the main thread,
/// which the bodies assert.
@MainActor
final class Radios: NSObject, IosRadios {
    private var sink: IosRadioSink?
    private var central: BleCentral?
    private var ranging: Ranging?
    private var motion: Motion?
    private var card: Card?
    private var bluetoothState = RadioState.unknown
    private var nfcState = RadioState.unknown

    // The interface Kotlin declares has an argument for each.
    // swiftlint:disable:next function_parameter_count
    nonisolated func start(
        service: String,
        challenge: String,
        response: String,
        verdict: String,
        signal: String,
        ranging: [String],
        sink: IosRadioSink
    ) {
        // With fewer than three, nothing matches
        // and the phone never ranges.
        let ranging = ranging + Array(repeating: "", count: max(0, 3 - ranging.count))
        let identifiers = LabService(
            service: service,
            challenge: challenge,
            response: response,
            verdict: verdict,
            signal: signal,
            rangingService: ranging[0],
            rangingWrite: ranging[1],
            rangingNotify: ranging[2]
        )
        MainActor.assumeIsolated { begin(identifiers, sink) }
    }

    private func begin(_ identifiers: LabService, _ sink: IosRadioSink) {
        guard central == nil else { return }
        self.sink = sink
        let central = BleCentral(identifiers: identifiers) { [weak self] report in
            self?.pass(report)
        }
        self.central = central
        ranging = Ranging(
            configured: { reader, data in
                sink.rangingConfigured(reader: reader.text, bytes: data)
            },
            ranged: { reader, distance in
                sink.ranged(reader: reader.text, metres: distance.metres)
            },
            ended: { reader, reason in sink.rangingEnded(reader: reader.text, reason: reason) }
        )
        motion = Motion { acceleration, rotation in
            sink.moved(g: acceleration.g, radiansPerSecond: rotation.radiansPerSecond)
        }
        let card = Card(
            received: { command in sink.commandReceived(bytes: command) },
            changed: { [weak self] state in
                self?.nfcState = state
                sink.nfcChanged(state: state.rawValue)
            },
            lost: { sink.fieldLost() }
        )
        self.card = card
        central.start()
        card.check()
    }

    private func pass(_ report: RadioReport) {
        guard let sink else { return }
        switch report {
        case let .bluetoothChanged(radio):
            bluetoothState = radio
            sink.bluetoothChanged(state: radio.rawValue)
        case let .readerSeen(reader, name, manufacturer, rssi):
            sink.readerSeen(
                reader: reader.text, name: name, manufacturer: manufacturer, dbm: Int32(rssi.dbm)
            )
        case let .readerConnected(reader):
            sink.readerConnected(reader: reader.text)
        case let .connectFailed(reader, reason):
            sink.connectFailed(reader: reader.text, reason: reason)
        case let .readerDropped(reader):
            sink.readerDropped(reader: reader.text)
        case let .rssiRead(reader, rssi):
            sink.rssiRead(reader: reader.text, dbm: Int32(rssi.dbm))
        case let .challengeReceived(reader, bytes):
            sink.challengeReceived(reader: reader.text, bytes: bytes)
        case let .verdictReceived(reader, bytes):
            sink.verdictReceived(reader: reader.text, bytes: bytes)
        case .rangingAvailable, .rangingReceived:
            passRanging(report, to: sink)
        }
    }

    private func passRanging(_ report: RadioReport, to sink: IosRadioSink) {
        switch report {
        case let .rangingAvailable(reader):
            sink.rangingAvailable(reader: reader.text)
        case let .rangingReceived(reader, bytes):
            sink.rangingReceived(reader: reader.text, bytes: bytes)
        default:
            break
        }
    }

    nonisolated func bluetooth() -> Int32 {
        MainActor.assumeIsolated { bluetoothState.rawValue }
    }

    nonisolated func uwb() -> Int32 {
        MainActor.assumeIsolated { (ranging?.state ?? .unknown).rawValue }
    }

    nonisolated func nfc() -> Int32 {
        MainActor.assumeIsolated { nfcState.rawValue }
    }

    nonisolated func startScan() {
        MainActor.assumeIsolated { central?.startScan() }
    }

    nonisolated func stopScan() {
        MainActor.assumeIsolated { central?.stopScan() }
    }

    nonisolated func connect(reader: String, withinSeconds seconds: Double) {
        MainActor.assumeIsolated {
            central?.connect(reader: ReaderId(text: reader), within: .seconds(seconds))
        }
    }

    nonisolated func disconnect(reader: String) {
        MainActor.assumeIsolated { central?.disconnect(reader: ReaderId(text: reader)) }
    }

    nonisolated func write(reader: String, bytes: Data) {
        MainActor.assumeIsolated { central?.write(reader: ReaderId(text: reader), bytes: bytes) }
    }

    nonisolated func writeSignal(reader: String, bytes: Data) {
        MainActor.assumeIsolated {
            central?.writeSignal(reader: ReaderId(text: reader), bytes: bytes)
        }
    }

    nonisolated func writeRanging(reader: String, bytes: Data) {
        MainActor.assumeIsolated {
            central?.writeRanging(reader: ReaderId(text: reader), bytes: bytes)
        }
    }

    nonisolated func startRanging(reader: String, accessory: Data) {
        MainActor.assumeIsolated {
            ranging?.start(reader: ReaderId(text: reader), accessory: accessory)
        }
    }

    nonisolated func stopRanging(reader: String) {
        MainActor.assumeIsolated { ranging?.stop(reader: ReaderId(text: reader)) }
    }

    nonisolated func startMotion() {
        MainActor.assumeIsolated { motion?.start() }
    }

    nonisolated func stopMotion() {
        MainActor.assumeIsolated { motion?.stop() }
    }

    nonisolated func startCard() {
        MainActor.assumeIsolated { card?.start() }
    }

    nonisolated func stopCard() {
        MainActor.assumeIsolated { card?.stop() }
    }

    nonisolated func close() {
        MainActor.assumeIsolated {
            central?.stopScan()
            ranging?.close()
            motion?.stop()
            card?.stop()
        }
    }
}
