package skeleton.ui

import androidx.compose.material3.contentColorFor
import kotlin.test.Test
import kotlin.test.assertEquals
import skeleton.core.Appearance
import skeleton.core.theme

class ThemeTest {
    @Test
    fun materialWritesInTheColourMeantForWhatIsBehind() {
        for (appearance in listOf(Appearance.LIGHT, Appearance.DARK)) {
            val theme = theme(appearance, deviceIsDark = false)
            val scheme = theme.forMaterial()
            val written =
                listOf(
                    theme.background to theme.text,
                    theme.raised to theme.text,
                    theme.accent to theme.onAccent,
                    theme.chosen to theme.onChosen,
                    theme.danger to theme.onDanger,
                )
            for ((behind, words) in written) {
                assertEquals(words, scheme.contentColorFor(behind), "$appearance, on $behind")
            }
        }
    }
}
