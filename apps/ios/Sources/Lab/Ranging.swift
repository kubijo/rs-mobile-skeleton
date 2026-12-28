import Foundation
import NearbyInteraction

/// Measures the distance to readers by ultra-wideband.
///
/// The reader's firmware and iOS agree on a session
/// through two blocks of data that no app is meant to read:
/// one from the reader starts it, and iOS answers with one.
///
/// None of this has run on a phone.
@MainActor
final class Ranging: NSObject {
    private let configured: (ReaderId, Data) -> Void
    private let ranged: (ReaderId, Distance) -> Void
    private let ended: (ReaderId, String) -> Void
    private var sessions: [ReaderId: NISession] = [:]

    init(
        configured: @escaping (ReaderId, Data) -> Void,
        ranged: @escaping (ReaderId, Distance) -> Void,
        ended: @escaping (ReaderId, String) -> Void
    ) {
        self.configured = configured
        self.ranged = ranged
        self.ended = ended
    }

    /// Not whether it is allowed: iOS asks for that when the first session runs.
    var state: RadioState {
        NISession.deviceCapabilities.supportsPreciseDistanceMeasurement ? .on : .unsupported
    }

    func start(reader: ReaderId, accessory: Data) {
        stop(reader: reader)
        do {
            let configuration = try NINearbyAccessoryConfiguration(data: accessory)
            let session = NISession()
            session.delegate = self
            sessions[reader] = session
            session.run(configuration)
        } catch {
            ended(reader, error.localizedDescription)
        }
    }

    func stop(reader: ReaderId) {
        sessions.removeValue(forKey: reader)?.invalidate()
    }

    func close() {
        for session in sessions.values {
            session.invalidate()
        }
        sessions.removeAll()
    }

    private func reader(of session: NISession) -> ReaderId? {
        sessions.first { $0.value === session }?.key
    }
}

extension Ranging: NISessionDelegate {
    nonisolated func session(
        _ session: NISession,
        didGenerateShareableConfigurationData data: Data,
        for _: NINearbyObject
    ) {
        MainActor.assumeIsolated {
            guard let reader = reader(of: session) else { return }
            configured(reader, data)
        }
    }

    nonisolated func session(_ session: NISession, didUpdate nearbyObjects: [NINearbyObject]) {
        guard let metres = nearbyObjects.first?.distance else { return }
        MainActor.assumeIsolated {
            guard let reader = reader(of: session) else { return }
            ranged(reader, Distance(metres: metres))
        }
    }

    nonisolated func session(
        _ session: NISession,
        didRemove _: [NINearbyObject],
        reason _: NINearbyObject.RemovalReason
    ) {
        MainActor.assumeIsolated {
            guard let reader = reader(of: session) else { return }
            sessions.removeValue(forKey: reader)
            ended(reader, "the reader stopped answering")
        }
    }

    nonisolated func session(_ session: NISession, didInvalidateWith error: Error) {
        let reason = error.localizedDescription
        MainActor.assumeIsolated {
            // A session this side ended is already forgotten.
            guard let reader = reader(of: session) else { return }
            sessions.removeValue(forKey: reader)
            ended(reader, reason)
        }
    }
}
