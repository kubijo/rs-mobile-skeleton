import SwiftUI

@main
struct ShellApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            LockScreen(model: model)
        }
    }
}
