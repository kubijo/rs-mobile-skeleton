package skeleton.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

private val TIMEOUT = 5.seconds
private val MOMENT = 1.milliseconds

/** A clock that only moves when the test says so. */
private class Clock {
    private var now = Duration.ZERO
    private val due = mutableListOf<Pair<Duration, () -> Unit>>()

    fun later(delay: Duration, action: () -> Unit) {
        due += (now + delay) to action
    }

    fun pass(time: Duration) {
        now += time
        val ready = due.filter { it.first <= now }
        due.removeAll(ready)
        ready.forEach { it.second() }
    }
}

class RequestQueueTest {
    private val clock = Clock()
    private val queue = RequestQueue(TIMEOUT, clock::later)
    private val sent = mutableListOf<String>()

    private fun request(name: String, goesOut: Boolean = true) {
        queue.add {
            if (goesOut) sent += name
            goesOut
        }
    }

    @Test
    fun oneGoesOutAtATime() {
        request("a")
        request("b")
        request("c")
        assertEquals(listOf("a"), sent)

        queue.answered()
        assertEquals(listOf("a", "b"), sent)
        queue.answered()
        assertEquals(listOf("a", "b", "c"), sent)
    }

    @Test
    fun oneThatDoesNotGoOutIsNotWaitedFor() {
        request("a")
        request("refused", goesOut = false)
        request("b")

        queue.answered()
        assertEquals(listOf("a", "b"), sent)
    }

    @Test
    fun anAnswerToNothingStartsNothing() {
        queue.answered()
        request("a")
        request("b")
        assertEquals(listOf("a"), sent)
    }

    @Test
    fun anAnswerThatNeverComesIsGivenUpOn() {
        request("a")
        request("b")
        clock.pass(TIMEOUT - MOMENT)
        assertEquals(listOf("a"), sent)

        clock.pass(MOMENT)
        assertEquals(listOf("a", "b"), sent)
    }

    @Test
    fun aTimeoutForAnAnsweredRequestDoesNotEndTheNext() {
        request("a")
        request("b")
        request("c")
        clock.pass(TIMEOUT - MOMENT)
        queue.answered()
        assertEquals(listOf("a", "b"), sent)

        // The first request's time is up, but it was answered; the second has only just gone out.
        clock.pass(MOMENT)
        assertEquals(listOf("a", "b"), sent)
        clock.pass(TIMEOUT - MOMENT)
        assertEquals(listOf("a", "b", "c"), sent)
    }

    @Test
    fun clearingForgetsWhatWaitsAndWhatIsOut() {
        request("a")
        request("b")
        queue.clear()

        queue.answered()
        clock.pass(TIMEOUT)
        assertEquals(listOf("a"), sent)

        request("c")
        assertEquals(listOf("a", "c"), sent)
    }

    @Test
    fun aRequestMayClearTheQueueItIsIn() {
        request("a")
        queue.add {
            queue.clear()
            false
        }
        request("lost")
        queue.answered()

        assertEquals(listOf("a"), sent)
        request("b")
        assertEquals(listOf("a", "b"), sent)
    }
}
