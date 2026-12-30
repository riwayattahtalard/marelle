package io.github.riwayattahtalard.marelle.design

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteTest {
    private fun contrast(a: Color, b: Color): Float {
        val (dark, light) = listOf(a.luminance(), b.luminance()).sorted()
        return (light + 0.05f) / (dark + 0.05f)
    }

    /** 4.5: what WCAG AA asks of small text. */
    @Test
    fun `every text can be read on its ground`() {
        val pairs = buildList {
            for (ground in listOf(Palette.Ground, Palette.Sink, Palette.Panel, Palette.Raised)) {
                add(Palette.Ink to ground)
                add(Palette.Mute to ground)
            }
            for (accent in listOf(Palette.Citron, Palette.Peach, Palette.Lilac, Palette.Coral)) add(Palette.OnAccent to accent)
        }
        for ((text, ground) in pairs) assertTrue("$text on $ground: ${contrast(text, ground)}", contrast(text, ground) >= 4.5f)
    }
}
