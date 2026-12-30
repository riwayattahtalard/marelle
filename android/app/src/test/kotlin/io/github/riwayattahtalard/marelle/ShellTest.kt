package io.github.riwayattahtalard.marelle

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The real activity, drawn without a phone. The pictures land in `build/screens`. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "fr-w411dp-h891dp-xxhdpi")
class ShellTest {
    @get:Rule
    val app = createAndroidComposeRule<MainActivity>()

    private fun tab(name: String) = app.onNode(hasText(name) and isSelectable())
    private fun picture(name: String) = app.onRoot().captureRoboImage("build/screens/$name.png")

    @Test
    fun `a tab opens its page`() {
        picture("home")
        tab("Mon PC").performClick().assertIsSelected()
        app.onNode(hasText("Vous lancerez les jeux de votre PC d'ici.")).assertIsDisplayed()
        picture("pc")
    }

    @Test
    fun `back goes home, then leaves`() {
        val back = app.activity.onBackPressedDispatcher
        tab("Amis").performClick().assertIsSelected()
        app.runOnUiThread { back.onBackPressed() }
        tab("Accueil").assertIsSelected()
        // Nothing of ours holds the next one: Android leaves the app
        assertFalse(back.hasEnabledCallbacks())
    }

    @Test
    fun `the page stays when the screen turns`() {
        tab("Catalogue").performClick()
        app.activityRule.scenario.recreate()
        tab("Catalogue").assertIsSelected()
    }

    @Test
    @Config(qualifiers = "fr-w320dp-h568dp-xhdpi", fontScale = 2f)
    fun `a small phone with large text`() {
        tab("Accueil").assertIsSelected()
        picture("small-large-text")
    }

    @Test
    @Config(qualifiers = "fr-w891dp-h411dp-land-xxhdpi")
    fun `lying down`() = picture("landscape")
}
