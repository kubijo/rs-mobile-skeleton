import SkeletonUI
import UIKit
import WidgetKit

/// For what iOS tells only a delegate, and SwiftUI does not pass on.
final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(
        _: UIApplication,
        didFinishLaunchingWithOptions _: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        IosAppKt.publishShortcuts()
        return true
    }

    func application(
        _: UIApplication,
        configurationForConnecting session: UISceneSession,
        options _: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        if session.role == .windowApplication {
            configuration.delegateClass = SceneDelegate.self
        }
        return configuration
    }
}

final class SceneDelegate: NSObject, UIWindowSceneDelegate {
    /// Where a choice from the icon's menu arrives if it started the app.
    func scene(_: UIScene, willConnectTo _: UISceneSession, options: UIScene.ConnectionOptions) {
        if let chosen = options.shortcutItem {
            open(chosen)
        }
    }

    /// Where it arrives if the app was already running.
    func windowScene(
        _: UIWindowScene,
        performActionFor chosen: UIApplicationShortcutItem,
        completionHandler: @escaping (Bool) -> Void
    ) {
        open(chosen)
        completionHandler(true)
    }

    func sceneDidEnterBackground(_: UIScene) {
        WidgetCenter.shared.reloadAllTimelines()
    }

    private func open(_ shortcut: UIApplicationShortcutItem) {
        IosAppKt.openScreen(link: shortcut.type)
    }
}
