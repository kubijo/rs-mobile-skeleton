package skeleton.ui

import kotlin.time.Duration

/**
 * Requests to something that takes one at a time, as Android's Bluetooth connections do.
 *
 * A request returns whether it went out, and so whether an answer is to be waited for.
 *
 * After [timeout] an answer is taken as lost, and the next request goes out.
 *
 * It has no lock, so everything has to happen on one thread, [later]'s actions included.
 */
class RequestQueue(
    private val timeout: Duration,
    private val later: (delay: Duration, action: () -> Unit) -> Unit,
) {
    private val waiting = ArrayDeque<() -> Boolean>()
    private var busy = false

    /** Tells a late timeout which request it was for. */
    private var sent = 0

    fun add(request: () -> Boolean) {
        waiting.addLast(request)
        start()
    }

    /** An answer to nothing is ignored. */
    fun answered() {
        if (busy) {
            busy = false
            start()
        }
    }

    /** For when no more answers are coming. */
    fun clear() {
        waiting.clear()
        busy = false
    }

    private fun start() {
        while (!busy) {
            val request = waiting.removeFirstOrNull() ?: return
            if (request()) {
                busy = true
                sent += 1
                val mine = sent
                later(timeout) { if (busy && sent == mine) answered() }
            }
        }
    }
}
