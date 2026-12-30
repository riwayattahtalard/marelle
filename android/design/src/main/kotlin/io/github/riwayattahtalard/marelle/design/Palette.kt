package io.github.riwayattahtalard.marelle.design

import androidx.compose.ui.graphics.Color

/** The colours of the PC app (`crates/hydra-gpui/src/marelle.rs`): keep them the same. */
object Palette {
    val Ground = Color(0xFF1B1120)
    val Sink = Color(0xFF140C18)
    val Panel = Color(0xFF281A2E)
    val Raised = Color(0xFF37263F)
    val Ink = Color(0xFFF9F3FB)
    val Mute = Color(0xFFBFAFC7)

    /** The accent, and what is written on it. */
    val Citron = Color(0xFFE8F15B)
    val OnAccent = Color(0xFF1B1120)

    /** Emulation. */
    val Peach = Color(0xFFFFA27C)

    /** Recompilations and ports. */
    val Lilac = Color(0xFFC9AAFF)

    /** Danger. */
    val Coral = Color(0xFFF0566A)
}
