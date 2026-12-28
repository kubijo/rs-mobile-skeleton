package skeleton.ui

import androidx.compose.ui.window.ComposeUIViewController
import platform.Foundation.NSUserDefaults
import platform.UIKit.UIUserInterfaceStyle
import platform.UIKit.UIViewController
import skeleton.core.Appearance

/** Made once, as iOS may ask for the view more than once. */
private var shared: AppState? = null

@Suppress("FunctionName") // Named as iOS names what makes a view controller.
fun MainViewController(radios: IosRadios): UIViewController {
    val state = shared ?: AppState(IosLabPlatform(radios), IosSettingsStore()).also { shared = it }
    lateinit var controller: UIViewController
    controller =
        ComposeUIViewController(
            configure = {
                // The check wants an `Info.plist` key that `apps/ios/project.yml` sets.
                // Without it the app should lose frame rate, not fail to launch.
                enforceStrictPlistSanityCheck = false
            }
        ) {
            App(state) { look ->
                // For what iOS draws itself, such as the clock and the keyboard.
                controller.overrideUserInterfaceStyle =
                    when (look.appearance) {
                        Appearance.AUTO -> UIUserInterfaceStyle.UIUserInterfaceStyleUnspecified
                        Appearance.LIGHT -> UIUserInterfaceStyle.UIUserInterfaceStyleLight
                        Appearance.DARK -> UIUserInterfaceStyle.UIUserInterfaceStyleDark
                    }
            }
        }
    return controller
}

private class IosSettingsStore : SettingsStore {
    private val defaults = NSUserDefaults.standardUserDefaults

    override fun load(): String? = defaults.stringForKey(KEY)

    override fun save(text: String) = defaults.setObject(text, forKey = KEY)

    private companion object {
        const val KEY = "settings"
    }
}
