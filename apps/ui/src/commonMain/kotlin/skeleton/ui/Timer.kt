package skeleton.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import skeleton.core.Focus
import skeleton.core.FocusEffect
import skeleton.core.FocusEvent
import skeleton.core.FocusView
import skeleton.core.Moment
import skeleton.core.Session

/** What the focus timer needs of its device. */
interface TimerPlatform {
    fun now(): Moment

    /** Never gets a [FocusEffect.Save], which goes to the timer's [TextStore]. */
    fun perform(effect: FocusEffect)

    /** Asks the person to allow notifications, unless they have, and answers whether they do. */
    fun askToAnnounce(answer: (Boolean) -> Unit)
}

class TimerModel(
    private val store: TextStore,
    private val platform: TimerPlatform,
    private val scope: CoroutineScope,
) {
    private val focus = Focus(store.load())
    private var countdown: Job? = null

    /** What is left of a running session. */
    var left: Duration by mutableStateOf(Duration.ZERO)
        private set

    var view: FocusView by mutableStateOf(taken(FocusEvent.Resumed))
        private set

    fun send(event: FocusEvent) {
        view = taken(event)
    }

    /** What the view's one button does. */
    fun act() {
        val idle = view.session == null
        send(if (idle) FocusEvent.StartRequested else FocusEvent.StopRequested)
    }

    /** Stays off without the permission. */
    fun announce(on: Boolean) {
        if (on) platform.askToAnnounce { send(FocusEvent.AnnouncementsSwitched(it)) }
        else send(FocusEvent.AnnouncementsSwitched(false))
    }

    private fun taken(event: FocusEvent): FocusView {
        val step = focus.handle(event, platform.now())
        step.effects.forEach { effect ->
            if (effect is FocusEffect.Save) store.save(effect.text) else platform.perform(effect)
        }
        countdown?.cancel()
        countdown =
            step.view.session?.let { session ->
                left = timeLeft(session)
                scope.launch { countDown(session) }
            }
        return step.view
    }

    /**
     * Reads the clock again each second. One long wait would end late, as Android stops counting it
     * while the device sleeps.
     */
    private suspend fun countDown(session: Session) {
        do {
            delay(left - (left.startedSeconds() - 1).seconds)
            left = timeLeft(session)
        } while (left > Duration.ZERO)
        send(FocusEvent.Resumed)
    }

    /** In whole milliseconds, as the core counts, so that both agree on when it is over. */
    private fun timeLeft(session: Session): Duration {
        val now = platform.now().at.toEpochMilliseconds()
        return (session.ends.toEpochMilliseconds() - now).milliseconds.coerceAtLeast(Duration.ZERO)
    }

    fun close() {
        countdown?.cancel()
        focus.close()
    }
}

/** With a part of a second as a whole one, so that a countdown shows zero only at its end. */
internal fun Duration.startedSeconds(): Long = (this + 1.seconds - 1.milliseconds).inWholeSeconds
