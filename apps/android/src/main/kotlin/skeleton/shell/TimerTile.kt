package skeleton.shell

import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import skeleton.core.FocusEvent

/** The timer among the quick settings. */
class TimerTile : TileService() {
    private val app
        get() = application as ShellApplication

    private val timer
        get() = app.state.timer

    override fun onStartListening() {
        super.onStartListening()
        app.platform.drawTile = ::draw
        draw()
    }

    override fun onStopListening() {
        super.onStopListening()
        app.platform.drawTile = null
    }

    private fun draw() {
        val tile = qsTile ?: return
        val view = timer.view
        tile.state = if (view.session == null) Tile.STATE_INACTIVE else Tile.STATE_ACTIVE
        tile.label = view.title
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) tile.subtitle = view.action
        tile.updateTile()
    }

    /** Does what the tile says, which may be behind. */
    override fun onClick() {
        super.onClick()
        val stops = qsTile?.state == Tile.STATE_ACTIVE
        timer.send(if (stops) FocusEvent.StopRequested else FocusEvent.StartRequested)
    }
}
