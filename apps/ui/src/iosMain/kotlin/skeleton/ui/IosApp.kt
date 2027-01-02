package skeleton.ui

import androidx.compose.ui.window.ComposeUIViewController
import kotlin.time.Clock
import kotlinx.cinterop.BetaInteropApi
import platform.Foundation.NSApplicationSupportDirectory
import platform.Foundation.NSBundle
import platform.Foundation.NSFileManager
import platform.Foundation.NSString
import platform.Foundation.NSTimeZone
import platform.Foundation.NSURL
import platform.Foundation.NSUTF8StringEncoding
import platform.Foundation.NSUserDomainMask
import platform.Foundation.create
import platform.Foundation.localTimeZone
import platform.Foundation.secondsFromGMT
import platform.Foundation.stringWithContentsOfURL
import platform.Foundation.writeToURL
import platform.UIKit.UIApplication
import platform.UIKit.UIApplicationShortcutIcon
import platform.UIKit.UIApplicationShortcutItem
import platform.UIKit.UIUserInterfaceStyle
import platform.UIKit.UIViewController
import platform.UIKit.shortcutItems
import skeleton.core.Appearance
import skeleton.core.FocusEffect
import skeleton.core.Moment
import skeleton.core.ScreenLink
import skeleton.core.UtcOffset
import skeleton.core.shortcuts

/** Made once, as iOS may ask for the view more than once, and for a screen before the view. */
private val shared by lazy {
    AppState(
        settings = FileStore("settings.json"),
        timer = FileStore("timer.json"),
        platform = IosTimerPlatform,
    )
}

@Suppress("FunctionName") // Named as iOS names what makes a view controller.
fun MainViewController(): UIViewController {
    lateinit var controller: UIViewController
    controller =
        ComposeUIViewController(
            configure = {
                // The check wants an `Info.plist` key that `apps/ios/project.yml` sets.
                // Without it the app should lose frame rate, not fail to launch.
                enforceStrictPlistSanityCheck = false
            }
        ) {
            App(shared) { look ->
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

/**
 * Shows the screen that [link] names, if it names one.
 *
 * It is plain text, as Kotlin does not properly export its value classes to Swift.
 */
fun openScreen(link: String) = shared.shell.open(ScreenLink(link))

/** Fills the menu that a long press on the app's icon opens. */
fun publishShortcuts() {
    UIApplication.sharedApplication.shortcutItems =
        shortcuts().map {
            UIApplicationShortcutItem(
                // iOS hands this back when the entry is chosen.
                type = it.link.text,
                localizedTitle = it.title,
                localizedSubtitle = null,
                icon = UIApplicationShortcutIcon.iconWithTemplateImageName("glyph_${it.icon.text}"),
                userInfo = null,
            )
        }
}

/**
 * The directory of the App Group, which the app shares with its widgets.
 *
 * A build signed without the group keeps its files to itself, and its widgets find nothing.
 */
private val directory: NSURL by lazy {
    val files = NSFileManager.defaultManager
    val group = NSBundle.mainBundle.objectForInfoDictionaryKey("AppGroup") as String
    files.containerURLForSecurityApplicationGroupIdentifier(group)
        ?: checkNotNull(
            files.URLForDirectory(
                NSApplicationSupportDirectory,
                inDomain = NSUserDomainMask,
                appropriateForURL = null,
                create = true,
                error = null,
            )
        )
}

@OptIn(BetaInteropApi::class)
private class FileStore(name: String) : TextStore {
    private val file = checkNotNull(directory.URLByAppendingPathComponent(name))

    override fun load(): String? =
        NSString.stringWithContentsOfURL(file, NSUTF8StringEncoding, error = null)

    override fun save(text: String) {
        NSString.create(string = text)
            .writeToURL(file, atomically = true, encoding = NSUTF8StringEncoding, error = null)
    }
}

private object IosTimerPlatform : TimerPlatform {
    override fun now(): Moment {
        val offset = NSTimeZone.localTimeZone.secondsFromGMT
        return Moment(Clock.System.now(), UtcOffset(offset.toInt()))
    }

    override fun perform(effect: FocusEffect) = Unit

    override fun askToAnnounce(answer: (Boolean) -> Unit) = answer(false)
}
