import Foundation
import NearbyInteraction

/// The phone's ultra-wideband radio, measuring the distance to readers.
///
/// iOS ranges with an accessory through data neither side's app is meant to read: the reader's
/// firmware writes a block for the phone, and the phone answers with one for the firmware. This
/// starts a session from the first and hands back the second.
///
/// None of this has run on a phone.
@MainActor
final class Ranging: NSObject {
    private let configured: (String, Data) -> Void
    private let ranged: (String, Int32) -> Void
    private let ended: (String, String) -> Void
    private var sessions: [String: NISession] = [:]

    init(
        configured: @escaping (String, Data) -> Void,
        ranged: @escaping (String, Int32) -> Void,
        ended: @escaping (String, String) -> Void
    ) {
        self.configured = configured
        self.ranged = ranged
        self.ended = ended
    }

    /// Whether this phone can measure distance. iOS asks the person when the first session runs.
    var state: RadioState {
        NISession.deviceCapabilities.supportsPreciseDistanceMeasurement ? .on : .unsupported
    }

    func start(reader: String, accessory: Data) {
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

    func stop(reader: String) {
        sessions.removeValue(forKey: reader)?.invalidate()
    }

    func close() {
        for session in sessions.values {
            session.invalidate()
        }
        sessions.removeAll()
    }

    private func reader(of session: NISession) -> String? {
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
        let centimetres = Int32((metres * 100).rounded())
        MainActor.assumeIsolated {
            guard let reader = reader(of: session) else { return }
            ranged(reader, centimetres)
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
            // A session this side invalidated is already forgotten, and says nothing.
            guard let reader = reader(of: session) else { return }
            sessions.removeValue(forKey: reader)
            ended(reader, reason)
        }
    }
}
