import Foundation
import Observation

/// The lab screen's logic: pass events to the core, show what it returns, do what it asks.
///
/// Everything runs on the main actor, so events reach the core one at a time and in order.
@MainActor
@Observable
final class LabModel {
    private let lab = Lab()
    @ObservationIgnored private var central: BleCentral?
    @ObservationIgnored private var motion: Motion?
    @ObservationIgnored private var card: Card?

    private(set) var view: LabView

    init() {
        view = lab.view()
    }

    /// Creates the radios' owners. Called when the screen first appears and not before,
    /// because creating the Bluetooth one is what makes iOS ask for permission.
    func start() {
        guard central == nil else { return }
        let central = BleCentral(identifiers: labIdentifiers()) { [weak self] event in
            self?.send(event)
        }
        self.central = central
        motion = Motion { [weak self] acceleration, rotation in
            self?.send(.moved(acceleration: acceleration, rotation: rotation))
        }
        let card = Card(
            received: { [weak self] command in self?.answer(command) },
            changed: { [weak self] radio in self?.send(.nfcChanged(radio: radio)) },
            lost: { [weak self] in self?.send(.fieldLost) }
        )
        self.card = card
        central.start()
        card.check()
    }

    func send(_ event: LabEvent) {
        let step = lab.handle(event: event)
        view = step.view
        for effect in step.effects {
            perform(effect)
        }
    }

    /// A card command goes to the core and its answer comes straight back, for the NFC session
    /// to return to the reader.
    private func answer(_ command: Data) -> Data? {
        let step = lab.handle(event: .commandReceived(bytes: command))
        view = step.view
        for effect in step.effects {
            if case let .answerCommand(bytes) = effect {
                return bytes
            }
        }
        return nil
    }

    private func perform(_ effect: LabEffect) {
        switch effect {
        case .startScan: central?.startScan()
        case .stopScan: central?.stopScan()
        case let .connect(reader): central?.connect(reader: reader)
        case let .disconnect(reader): central?.disconnect(reader: reader)
        case let .writeResponse(reader, bytes): central?.write(reader: reader, bytes: bytes)
        case .startMotion: motion?.start()
        case .stopMotion: motion?.stop()
        case .startCard: card?.start()
        case .stopCard: card?.stop()
        // Returned to the NFC session by `answer`.
        case .answerCommand: break
        }
    }
}
