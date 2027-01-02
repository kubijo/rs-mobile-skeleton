package skeleton.ui

import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import skeleton.core.Focus
import skeleton.core.FocusEffect
import skeleton.core.FocusEvent
import skeleton.core.Moment
import skeleton.core.UtcOffset

// What takes a device's place in the tests and the gallery.

/** Forgets when the app stops. */
class MemoryStore(private var text: String? = null) : TextStore {
    override fun load(): String? = text

    override fun save(text: String) {
        this.text = text
    }
}

/** Its clock starts at a noon and moves only by [pass]. Nothing shows outside the app. */
class PretendPlatform(private val allowsNotifications: Boolean = true) : TimerPlatform {
    private var time = Instant.parse("2026-01-01T12:00:00Z")

    fun pass(span: Duration) {
        time += span
    }

    override fun now() = Moment(time, UtcOffset(0))

    override fun perform(effect: FocusEffect) = Unit

    override fun askToAnnounce(answer: (Boolean) -> Unit) = answer(allowsNotifications)
}

/** What a timer keeps that finished a session on each of the last [count] days, and today. */
fun sessionsBefore(now: Moment, count: Int): MemoryStore {
    val store = MemoryStore()
    Focus(null).use { focus ->
        for (ago in count downTo 0) {
            val end = now.at - ago.days
            val steps =
                listOf(
                    focus.handle(FocusEvent.StartRequested, now.copy(at = end - 1.hours)),
                    focus.handle(FocusEvent.Resumed, now.copy(at = end)),
                )
            steps
                .flatMap { it.effects }
                .filterIsInstance<FocusEffect.Save>()
                .forEach { store.save(it.text) }
        }
    }
    return store
}
