package skeleton.ui

import kotlin.math.abs
import kotlin.math.roundToInt
import skeleton.core.Radio
import skeleton.core.Ranging
import skeleton.core.Trigger

// How the lab's screen puts the core's values into words and numbers.

private const val HUNDRED = 100

/** A number to two decimal places. Shared Kotlin has no `String.format`. */
internal fun Float.hundredths(): String {
    val scaled = (abs(this) * HUNDRED).roundToInt()
    val sign = if (this < 0 && scaled != 0) "-" else ""
    return "$sign${scaled / HUNDRED}.${(scaled % HUNDRED).toString().padStart(2, '0')}"
}

internal fun Radio.words(): String =
    when (this) {
        Radio.UNKNOWN -> "not checked yet"
        Radio.UNSUPPORTED -> "not available on this phone"
        Radio.UNAUTHORIZED -> "not allowed yet"
        Radio.OFF -> "switched off"
        Radio.ON -> "on"
    }

/** Where ranging with a reader stands, or nothing when it was never asked for. */
internal fun Ranging.words(centimetres: UInt?): String? =
    when (this) {
        Ranging.OFF -> null
        Ranging.ASKED -> "asked the reader"
        Ranging.STARTING -> "waiting for the first measurement"
        Ranging.MEASURING -> centimetres?.metres() ?: "measuring"
        Ranging.REFUSED -> "not measured"
    }

/** Centimetres as metres to two decimal places. */
internal fun UInt.metres(): String {
    val whole = this / HUNDRED.toUInt()
    val rest = (this % HUNDRED.toUInt()).toString().padStart(2, '0')
    return "$whole.$rest m"
}

internal fun Trigger.words(): String =
    when (this) {
        Trigger.MANUAL -> "On tap"
        Trigger.HELD -> "In range"
        Trigger.NEAR -> "When near"
    }
