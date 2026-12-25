import SwiftUI

@main
struct ShellApp: App {
    @State private var model = AppModel()
    @State private var lab = LabModel()

    var body: some Scene {
        WindowGroup {
            NavigationStack {
                LockScreen(model: model)
                    .toolbar {
                        NavigationLink("Wireless lab") { LabScreen(model: lab) }
                    }
            }
        }
    }
}
