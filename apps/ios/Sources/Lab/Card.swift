import CoreNFC
import Foundation

/// The phone as a contactless card.
///
/// Apple allows this only with its card emulation entitlement,
/// which `app.toml` switches on, and only on a phone that is
/// in the European Economic Area with an account from there.
/// Everywhere else this reports that NFC is unsupported.
@MainActor
final class Card {
    private let received: (Data) -> Data?
    private let changed: (RadioState) -> Void
    private let lost: () -> Void
    private var session: Task<Void, Never>?

    /// `received` returns the answer to a command, or `nil` to stay silent.
    init(
        received: @escaping (Data) -> Data?,
        changed: @escaping (RadioState) -> Void,
        lost: @escaping () -> Void
    ) {
        self.received = received
        self.changed = changed
        self.lost = lost
    }

    func check() {
        Task {
            guard #available(iOS 17.4, *), NFCReaderSession.readingAvailable, CardSession.isSupported else {
                changed(.unsupported)
                return
            }
            changed(await CardSession.isEligible ? .on : .unsupported)
        }
    }

    func start() {
        guard session == nil, #available(iOS 17.4, *) else { return }
        session = Task { [weak self] in
            await self?.run()
            self?.session = nil
        }
    }

    func stop() {
        session?.cancel()
        session = nil
    }

    @available(iOS 17.4, *)
    private func run() async {
        do {
            let session = try await CardSession()
            defer { session.invalidate() }
            for try await event in session.eventStream {
                if Task.isCancelled { return }
                switch event {
                case .readerDetected:
                    try await session.startEmulation()
                case let .received(command):
                    if let answer = received(command.payload) {
                        try await command.respond(response: answer)
                    }
                case .readerDeselected:
                    lost()
                case .sessionInvalidated:
                    return
                default:
                    break
                }
            }
        } catch {
            changed(.unsupported)
        }
    }
}
