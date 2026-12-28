package skeleton.shell.lab

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.SystemClock
import kotlin.math.sqrt
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import skeleton.core.Acceleration
import skeleton.core.RotationRate

private val REPORT_EVERY = 200.milliseconds

/** Reports how the phone is moved and turned. */
class Motion(context: Context, private val report: (Acceleration, RotationRate) -> Unit) :
    SensorEventListener {
    private val sensors = context.getSystemService(SensorManager::class.java)
    private var acceleration = Acceleration(0f)
    private var rotation = RotationRate(0f)
    private var reportedAt = Duration.ZERO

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
                acceleration = Acceleration(magnitude / SensorManager.GRAVITY_EARTH)
            Sensor.TYPE_GYROSCOPE -> rotation = RotationRate(magnitude)
        }
        val now = SystemClock.elapsedRealtime().milliseconds
        if (now - reportedAt >= REPORT_EVERY) {
            reportedAt = now
            report(acceleration, rotation)
        }
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit
}
