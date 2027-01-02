package skeleton.ui

import androidx.compose.ui.window.ComposeUIViewController
import kotlin.time.Clock
import platform.Foundation.NSTimeZone
import platform.Foundation.NSUserDefaults
import platform.Foundation.localTimeZone
import platform.Foundation.secondsFromGMT
import platform.UIKit.UIUserInterfaceStyle
import platform.UIKit.UIViewController
import skeleton.core.Appearance
import skeleton.core.FocusEffect
import skeleton.core.Moment
import skeleton.core.UtcOffset

/** Made once, as iOS may ask for the view more than once. */
private var shared: AppState? = null

@Suppress("FunctionName") // Named as iOS names what makes a view controller.
fun MainViewController(): UIViewController {
    val state =
        shared
            ?: AppState(
                    settings = DefaultsStore("settings"),
                    timer = DefaultsStore("timer"),
                    platform = IosTimerPlatform,
                )
                .also { shared = it }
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

private class DefaultsStore(private val name: String) : TextStore {
    private val defaults = NSUserDefaults.standardUserDefaults

    override fun load(): String? = defaults.stringForKey(name)

    override fun save(text: String) = defaults.setObject(text, forKey = name)
}

private object IosTimerPlatform : TimerPlatform {
    override fun now(): Moment {
        val offset = NSTimeZone.localTimeZone.secondsFromGMT
        return Moment(Clock.System.now(), UtcOffset(offset.toInt()))
    }

    override fun perform(effect: FocusEffect) = Unit

    override fun askToAnnounce(answer: (Boolean) -> Unit) = answer(false)
}
