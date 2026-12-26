import Foundation
import SkeletonUI

/// The phone's radios and sensors, as the shared view asks for them.
///
/// The shared view is Kotlin, and Kotlin calls this through the interface it declares. It is
/// Swift's because Apple's card emulation has no form Kotlin can call, and Bluetooth, ranging and
/// motion are kept beside it. Kotlin calls every method on the main thread, which the bodies
/// assert.
@MainActor
final class Radios: NSObject, IosRadios {
    private var sink: IosRadioSink?
    private var central: BleCentral?
    private var ranging: Ranging?
    private var motion: Motion?
    private var card: Card?
    private var bluetoothState = RadioState.unknown
    private var nfcState = RadioState.unknown

    // One argument for each identifier, because that is how they cross from Kotlin.
    // swiftlint:disable:next function_parameter_count
    nonisolated func start(
        service: String,
        challenge: String,
        response: String,
        verdict: String,
        ranging: String,
        sink: IosRadioSink
    ) {
        let identifiers = LabService(
            service: service,
            challenge: challenge,
            response: response,
            verdict: verdict,
            ranging: ranging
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
            configured: { reader, data in sink.rangingConfigured(reader: reader, bytes: data) },
            ranged: { reader, centimetres in
                sink.ranged(reader: reader, centimetres: centimetres)
            },
            ended: { reader, reason in sink.rangingEnded(reader: reader, reason: reason) }
        )
        motion = Motion { acceleration, rotation in
            sink.moved(acceleration: acceleration, rotation: rotation)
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
        case let .readerSeen(reader, name, rssi):
            sink.readerSeen(reader: reader, name: name, rssi: Int32(rssi))
        case let .readerConnected(reader):
            sink.readerConnected(reader: reader)
        case let .connectFailed(reader, reason):
            sink.connectFailed(reader: reader, reason: reason)
        case let .readerDropped(reader):
            sink.readerDropped(reader: reader)
        case let .rssiRead(reader, rssi):
            sink.rssiRead(reader: reader, rssi: Int32(rssi))
        case let .challengeReceived(reader, bytes):
            sink.challengeReceived(reader: reader, bytes: bytes)
        case let .verdictReceived(reader, bytes):
            sink.verdictReceived(reader: reader, bytes: bytes)
        case .rangingAvailable, .rangingReceived:
            passRanging(report, to: sink)
        }
    }

    /// The reports about ranging, which travel over Bluetooth like the rest.
    private func passRanging(_ report: RadioReport, to sink: IosRadioSink) {
        switch report {
        case let .rangingAvailable(reader):
            sink.rangingAvailable(reader: reader)
        case let .rangingReceived(reader, bytes):
            sink.rangingReceived(reader: reader, bytes: bytes)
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

    nonisolated func connect(reader: String) {
        MainActor.assumeIsolated { central?.connect(reader: reader) }
    }

    nonisolated func disconnect(reader: String) {
        MainActor.assumeIsolated { central?.disconnect(reader: reader) }
    }

    nonisolated func write(reader: String, bytes: Data) {
        MainActor.assumeIsolated { central?.write(reader: reader, bytes: bytes) }
    }

    nonisolated func writeRanging(reader: String, bytes: Data) {
        MainActor.assumeIsolated { central?.writeRanging(reader: reader, bytes: bytes) }
    }

    nonisolated func startRanging(reader: String, accessory: Data) {
        MainActor.assumeIsolated { ranging?.start(reader: reader, accessory: accessory) }
    }

    nonisolated func stopRanging(reader: String) {
        MainActor.assumeIsolated { ranging?.stop(reader: reader) }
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
