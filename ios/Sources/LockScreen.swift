import SwiftUI

struct LockScreen: View {
    let model: AppModel

    private let info = appInfo()

    var body: some View {
        let unlocked = model.view.lock == .unlocked

        VStack(spacing: 16) {
            Text(info.name)
                .font(.title)
            Text(unlocked ? "Unlocked" : "Locked")
                .font(.largeTitle)
            if let after = model.view.relocksAfter {
                Text("Locks again after \(Int(after)) s")
            }
            Button(unlocked ? "Lock now" : "Unlock") {
                model.send(.toggleRequested)
            }
            .buttonStyle(.borderedProminent)
            Text("Opened \(model.view.unlockCount) times")
            Text("\(info.id) \(info.version) (\(info.build))")
                .font(.footnote)
        }
        .padding(24)
    }
}
