package skeleton.core

import kotlin.jvm.JvmInline
import kotlin.math.roundToInt

// The core's own types, as Kotlin sees them.
// The core says what each is, and its `uniffi.toml`
// says how the bindings make and read it.

@JvmInline value class TimerId(val number: ULong)

@JvmInline value class GlyphName(val text: String)

@JvmInline value class ReaderId(val text: String)

@JvmInline
value class Passphrase(val words: String) {
    /** Leaves the words out, so that no log gets them. */
    override fun toString(): String = "Passphrase"
}

@JvmInline
value class SignalStrength(val dbm: Byte) {
    companion object {
        private val READINGS = -127..126

        /** Returns `null` for the 127 with which Bluetooth says that it has no reading. */
        fun reported(dbm: Int): SignalStrength? =
            if (dbm in READINGS) SignalStrength(dbm.toByte()) else null
    }
}

@JvmInline value class Acceleration(val g: Float)

@JvmInline value class RotationRate(val radiansPerSecond: Float)

@JvmInline
value class Distance(val centimetres: UShort) {
    companion object {
        private const val CENTIMETRES_PER_METRE = 100

        /** The nearest there is, as a radio may measure less than nothing. */
        fun metres(metres: Float): Distance {
            val centimetres = (metres * CENTIMETRES_PER_METRE).roundToInt()
            return Distance(centimetres.coerceIn(0, UShort.MAX_VALUE.toInt()).toUShort())
        }
    }
}

@JvmInline
value class ShortAddress(val bytes: ByteArray) {
    init {
        require(bytes.size == SIZE) { "a radio's address has $SIZE bytes, not ${bytes.size}" }
    }

    private companion object {
        const val SIZE = 2
    }
}

@JvmInline value class SessionId(val number: UInt)

@JvmInline value class SessionKey(val bytes: ByteArray)

@JvmInline value class Channel(val number: UByte)

@JvmInline value class Preamble(val index: UByte)
