package skeleton.shell.lab

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.SystemClock
import kotlin.math.sqrt

private const val REPORT_EVERY_MS = 200L

/**
 * How the phone is moving: acceleration without gravity, in g, and rotation, in radians a second.
 *
 * The sensors report far more often than a screen or a decision needs, so the latest pair of
 * magnitudes is passed on a few times a second.
 */
class Motion(context: Context, private val report: (Float, Float) -> Unit) : SensorEventListener {
    private val sensors = context.getSystemService(SensorManager::class.java)
    private var acceleration = 0f
    private var rotation = 0f
    private var reportedAt = 0L

    fun start() {
        val sensors = sensors ?: return
        listOf(Sensor.TYPE_LINEAR_ACCELERATION, Sensor.TYPE_GYROSCOPE)
            .mapNotNull(sensors::getDefaultSensor)
            .forEach { sensors.registerListener(this, it, SensorManager.SENSOR_DELAY_UI) }
    }

    fun stop() {
        sensors?.unregisterListener(this)
    }

    override fun onSensorChanged(event: SensorEvent) {
        val (x, y, z) = event.values
        val magnitude = sqrt(x * x + y * y + z * z)
        when (event.sensor.type) {
            Sensor.TYPE_LINEAR_ACCELERATION ->
                acceleration = magnitude / SensorManager.GRAVITY_EARTH
            Sensor.TYPE_GYROSCOPE -> rotation = magnitude
        }
        val now = SystemClock.elapsedRealtime()
        if (now - reportedAt >= REPORT_EVERY_MS) {
            reportedAt = now
            report(acceleration, rotation)
        }
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit
}
