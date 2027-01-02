package skeleton.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout

class TimerTest {
    @Test
    fun anOpenAppNoticesTheEndAfterTheDeviceSlept() = runBlocking {
        val platform = PretendPlatform()
        val model = TimerModel(MemoryStore(), platform, this)
        model.act()
        assertEquals(25.minutes, model.left)

        platform.pass(1.hours)
        withTimeout(10.seconds) { while (model.view.session != null) delay(10.milliseconds) }
        assertEquals(listOf("Today"), model.view.days.map { it.title })
        model.close()
    }

    @Test
    fun aSessionOutlivesTheApp() = inScope { scope ->
        val platform = PretendPlatform()
        val store = MemoryStore()
        TimerModel(store, platform, scope).run {
            act()
            close()
        }

        platform.pass(10.minutes)
        val model = TimerModel(store, platform, scope)
        assertEquals("Stop", model.view.action)
        assertEquals(15.minutes, model.left)
        model.act()
        assertNull(model.view.session)
        model.close()
    }

    @Test
    fun theEndIsAnnouncedOnlyIfThePersonAllowsIt() = inScope { scope ->
        for (allowed in listOf(true, false)) {
            val model = TimerModel(MemoryStore(), PretendPlatform(allowed), scope)
            model.announce(true)
            assertEquals(allowed, model.view.announces)
            model.announce(false)
            assertEquals(false, model.view.announces)
            model.close()
        }
    }

    @Test
    fun aCountdownShowsZeroOnlyAtItsEnd() {
        assertEquals(60, 1.minutes.startedSeconds())
        assertEquals(60, (59.seconds + 1.milliseconds).startedSeconds())
        assertEquals(1, 1.milliseconds.startedSeconds())
        assertEquals(0, Duration.ZERO.startedSeconds())
    }

    private fun inScope(check: (CoroutineScope) -> Unit) = runBlocking { check(this) }
}
