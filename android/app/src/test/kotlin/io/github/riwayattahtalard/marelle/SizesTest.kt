package io.github.riwayattahtalard.marelle

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "fr-w411dp-h891dp-xxhdpi", application = TestMarelle::class)
class SizesTest : Screens() {
    @Test
    @Config(qualifiers = "fr-w320dp-h568dp-xhdpi", fontScale = 2f)
    fun `a small phone with large text`() {
        picture("small-connect")
        signedIn()
        picture("small-home")
        tab("Bibliothèque").performClick().assertIsSelected()
        picture("small-library")
        tab("Accueil").performClick()
        app.onNodeWithText("Portal").performClick()
        app.onNodeWithText("En cours").performScrollTo()
        picture("small-game")
    }

    @Test
    @Config(qualifiers = "fr-w891dp-h411dp-land-xxhdpi")
    fun `lying down`() {
        signedIn()
        picture("landscape-home")
        tab("Bibliothèque").performClick().assertIsSelected()
        picture("landscape-library")
        tab("Accueil").performClick()
        app.onNodeWithText("Portal").performClick()
        picture("landscape-game")
    }
}
