package skeleton.shell

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.skeleton_core.Core
import uniffi.skeleton_core.Effect
import uniffi.skeleton_core.Event
import uniffi.skeleton_core.TimerId
import uniffi.skeleton_core.ViewState

/**
 * The whole of the shell's logic: pass events to the core, show what it returns, do what it asks.
 *
 * Everything runs on the main thread, so events reach the core one at a time and in order.
 */
class AppModel : ViewModel() {
    private val core = Core()
    private val timers = mutableMapOf<TimerId, Job>()

    var view: ViewState by mutableStateOf(core.view())
        private set

    fun send(event: Event) {
        val step = core.handle(event)
        view = step.view
        step.effects.forEach(::perform)
    }

    private fun perform(effect: Effect) {
        when (effect) {
            is Effect.StartTimer ->
                timers[effect.id] =
                    viewModelScope.launch {
                        delay(effect.after.toMillis())
                        timers.remove(effect.id)
                        send(Event.TimerFired(effect.id))
                    }
            is Effect.CancelTimer -> timers.remove(effect.id)?.cancel()
        }
    }

    override fun onCleared() {
        super.onCleared()
        core.close()
    }
}
