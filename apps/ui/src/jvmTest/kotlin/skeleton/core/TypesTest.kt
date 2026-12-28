package skeleton.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull

class TypesTest {
    @Test
    fun aDistanceIsTheNearestToWhatWasMeasured() {
        assertEquals(Distance(142u), Distance.metres(1.416f))
        assertEquals(Distance(0u), Distance.metres(-0.2f))
        assertEquals(Distance(UShort.MAX_VALUE), Distance.metres(1_000f))
    }

    @Test
    fun noReadingIsNotAVeryStrongSignal() {
        assertEquals(SignalStrength(-60), SignalStrength.reported(-60))
        assertNull(SignalStrength.reported(127))
    }

    @Test
    fun anAddressOfTheWrongLengthIsRefused() {
        assertFailsWith<IllegalArgumentException> { ShortAddress(ByteArray(8)) }
    }

    @Test
    fun aPassphraseIsNotInWhatGetsLogged() {
        val event = LabEvent.PassphraseEntered(Passphrase("open sesame"))
        assertFalse("sesame" in event.toString())
    }
}
