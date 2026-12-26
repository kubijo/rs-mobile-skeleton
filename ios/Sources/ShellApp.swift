import Observation
import SwiftUI

/// The app's frame: the core says which screens there are and which one is showing.
@MainActor
@Observable
final class ShellModel {
    private let shell = Shell()

    let style = barStyle()
    private(set) var tabs: [TabItem]

    init() {
        tabs = shell.tabs()
    }

    var selected: Screen {
        tabs.first { $0.selected }?.screen ?? .key
    }

    func select(_ screen: Screen) {
        tabs = shell.select(screen: screen)
    }
}

@main
struct ShellApp: App {
    @State private var shell = ShellModel()
    @State private var model = AppModel()
    @State private var lab = LabModel()

    var body: some Scene {
        WindowGroup {
            VStack(spacing: 0) {
                Group {
                    switch shell.selected {
                    case .key: LockScreen(model: model)
                    case .lab: NavigationStack { LabScreen(model: lab) }
                    case .about: AboutScreen()
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                TabBar(tabs: shell.tabs, style: shell.style, select: shell.select)
            }
        }
    }
}

struct AboutScreen: View {
    private let info = appInfo()
    private let identifiers = labIdentifiers()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("About this app")
                .font(.title2)
            Text(info.name)
                .font(.headline)
            Text(info.id)
            Text("Version \(info.version) (\(info.build))")
            Text("Wireless lab service")
                .font(.headline)
            Text(identifiers.service)
                .font(.footnote)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
    }
}
