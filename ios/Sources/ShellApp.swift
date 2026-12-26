import SkeletonUI
import SwiftUI

/// All of iOS's half: put the shared view on screen, and lend it the phone's radios.
@main
struct ShellApp: App {
    var body: some Scene {
        WindowGroup {
            // The shared view fills the screen and keeps clear of the notch and the home bar
            // itself, which is how its tab bar's colour reaches the bottom edge.
            SharedView().ignoresSafeArea()
        }
    }
}

/// The shared view, which arrives as a view controller.
private struct SharedView: UIViewControllerRepresentable {
    func makeUIViewController(context _: Context) -> UIViewController {
        IosAppKt.MainViewController(radios: Radios())
    }

    func updateUIViewController(_: UIViewController, context _: Context) {}
}
