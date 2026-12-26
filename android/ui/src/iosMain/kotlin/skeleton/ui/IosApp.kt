package skeleton.ui

import androidx.compose.ui.window.ComposeUIViewController
import platform.UIKit.UIViewController

/** The app's state, made once: iOS may ask for the view more than once. */
private var shared: AppState? = null

/**
 * The whole app as one view controller, which is all the Swift side shows.
 *
 * [radios] is the Swift side's one contribution: the phone's radios and sensors.
 */
@Suppress("FunctionName") // Named as iOS names what makes a view controller.
fun MainViewController(radios: IosRadios): UIViewController {
    val state = shared ?: AppState(IosLabPlatform(radios)).also { shared = it }
    return ComposeUIViewController(
        configure = {
            // The check wants an `Info.plist` key Xcode's generated file is given in
            // `ios/project.yml`; a missing key should cost frame rate, not the launch.
            enforceStrictPlistSanityCheck = false
        }
    ) {
        App(state)
    }
}
