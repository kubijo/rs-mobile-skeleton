import SkeletonUI
import SwiftUI

@main
struct ShellApp: App {
    var body: some Scene {
        WindowGroup {
            // The view keeps clear of the notch and the home bar itself,
            // so that its tab bar's colour reaches the bottom edge.
            SharedView().ignoresSafeArea()
        }
    }
}

private struct SharedView: UIViewControllerRepresentable {
    func makeUIViewController(context _: Context) -> UIViewController {
        IosAppKt.MainViewController(radios: Radios())
    }

    func updateUIViewController(_: UIViewController, context _: Context) {}
}
