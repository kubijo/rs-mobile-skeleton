package skeleton.shell

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import skeleton.core.FocusEvent
import skeleton.ui.App
import skeleton.ui.Look

/** Shows the shared view, which needs an activity for the system's bars. */
class MainActivity : ComponentActivity() {
    private val state
        get() = (application as ShellApplication).state

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { App(state, ::colourBars) }
    }

    override fun onStart() {
        super.onStart()
        // "Today" may be another day than when this was last in sight.
        state.timer.send(FocusEvent.Resumed)
    }

    /** The view draws under the system's bars, so the clock and the buttons have to contrast. */
    private fun colourBars(look: Look) {
        val overDark = SystemBarStyle.dark(Color.TRANSPARENT)
        val overLight = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
        enableEdgeToEdge(
            statusBarStyle = if (look.darkTop) overDark else overLight,
            navigationBarStyle = if (look.darkBottom) overDark else overLight,
        )
    }
}
