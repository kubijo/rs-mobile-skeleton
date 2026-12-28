package skeleton.ui

import kotlin.math.abs
import kotlin.math.roundToInt
import skeleton.core.Acceleration
import skeleton.core.Distance
import skeleton.core.Radio
import skeleton.core.Ranging
import skeleton.core.RotationRate
import skeleton.core.SignalStrength
import skeleton.core.Trigger

private const val HUNDRED = 100

/** By hand, as shared Kotlin has no `String.format`. */
private fun Float.hundredths(): String {
    val scaled = (abs(this) * HUNDRED).roundToInt()
    val sign = if (this < 0 && scaled != 0) "-" else ""
    return sign + hundredths(scaled)
}

private fun hundredths(count: Int): String =
    "${count / HUNDRED}.${(count % HUNDRED).toString().padStart(2, '0')}"

internal fun Acceleration.words(): String = "${g.hundredths()} g"

internal fun RotationRate.words(): String = "${radiansPerSecond.hundredths()} rad/s"

internal fun SignalStrength.words(): String = "$dbm dBm"

internal fun Distance.words(): String = "${hundredths(centimetres.toInt())} m"

internal fun Radio.words(): String =
    when (this) {
        Radio.UNKNOWN -> "not checked yet"
        Radio.UNSUPPORTED -> "not available on this device"
        Radio.UNAUTHORIZED -> "not allowed yet"
        Radio.OFF -> "switched off"
        Radio.ON -> "on"
    }

internal fun Ranging.words(distance: Distance?): String? =
    when (this) {
        Ranging.OFF -> null
        Ranging.ASKED -> "asked the reader"
        Ranging.STARTING -> "waiting for the first measurement"
        Ranging.MEASURING -> distance?.words() ?: "measuring"
        Ranging.REFUSED -> "not measured"
    }

internal fun Trigger.words(): String =
    when (this) {
        Trigger.MANUAL -> "On tap"
        Trigger.HELD -> "In range"
        Trigger.NEAR -> "When near"
    }
