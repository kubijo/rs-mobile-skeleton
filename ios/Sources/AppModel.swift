import Foundation
import Observation

/// The whole of the shell's logic: pass events to the core, show what it returns, do what it asks.
///
/// Everything runs on the main actor, so events reach the core one at a time and in order.
@MainActor
@Observable
final class AppModel {
    private let core = Core()
    private var timers: [TimerId: Task<Void, Never>] = [:]

    private(set) var view: ViewState

    init() {
        view = core.view()
    }

    func send(_ event: Event) {
        let step = core.handle(event: event)
        view = step.view
        for effect in step.effects {
            perform(effect)
        }
    }

    private func perform(_ effect: Effect) {
        switch effect {
        case let .startTimer(id, after):
            timers[id] = Task { [weak self] in
                try? await Task.sleep(for: .seconds(after))
                guard !Task.isCancelled else { return }
                self?.timers[id] = nil
                self?.send(.timerFired(id: id))
            }
        case let .cancelTimer(id):
            timers.removeValue(forKey: id)?.cancel()
        }
    }
}
