package skeleton.ui

import androidx.compose.ui.window.ComposeUIViewController
import platform.Foundation.NSUserDefaults
import platform.UIKit.UIUserInterfaceStyle
import platform.UIKit.UIViewController
import skeleton.core.Theme

/** The app's state, made once: iOS may ask for the view more than once. */
private var shared: AppState? = null

/**
 * The whole app as one view controller, which is all the Swift side shows.
 *
 * [radios] is the Swift side's one contribution: the phone's radios and sensors.
 */
@Suppress("FunctionName") // Named as iOS names what makes a view controller.
fun MainViewController(radios: IosRadios): UIViewController {
    val state =
        shared ?: AppState(IosLabPlatform(radios), IosSettingsStore()).also { shared = it }
    lateinit var controller: UIViewController
    controller =
        ComposeUIViewController(
            configure = {
                // The check wants an `Info.plist` key Xcode's generated file is given in
                // `ios/project.yml`; a missing key should cost frame rate, not the launch.
                enforceStrictPlistSanityCheck = false
            }
        ) {
            App(state) { theme, _ ->
                // Tells iOS which way this view is themed, so that what iOS draws over and
                // around it, the clock and the keyboard among it, comes out to match.
                controller.overrideUserInterfaceStyle =
                    when (theme) {
                        Theme.AUTO -> UIUserInterfaceStyle.UIUserInterfaceStyleUnspecified
                        Theme.LIGHT -> UIUserInterfaceStyle.UIUserInterfaceStyleLight
                        Theme.DARK -> UIUserInterfaceStyle.UIUserInterfaceStyleDark
                    }
            }
        }
    return controller
}

/** The settings' text in the app's own defaults, which is where iOS keeps small things. */
private class IosSettingsStore : SettingsStore {
    private val defaults = NSUserDefaults.standardUserDefaults

    override fun load(): String? = defaults.stringForKey(KEY)

    override fun save(text: String) = defaults.setObject(text, forKey = KEY)

    private companion object {
        const val KEY = "settings"
    }
}
