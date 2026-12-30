package io.github.riwayattahtalard.marelle

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "fr-w411dp-h891dp-xxhdpi", application = TestMarelle::class)
class ShellTest : Screens() {
    @Test
    fun `the library is searched and filtered`() {
        signedIn()
        picture("home")
        tab("Bibliothèque").performClick().assertIsSelected()
        picture("library")
        app.onNodeWithText("Émulation").performClick()
        app.onNodeWithText("Pokémon Colosseum").assertIsDisplayed()
        app.onNodeWithText("Portal").assertDoesNotExist()
        app.onNodeWithText("Tout").performClick()
        press("Afficher en liste")
        picture("library-list")
        app.onNode(hasSetTextAction()).performTextInput("pokemon")
        app.onNodeWithText("Pokémon Colosseum").assertIsDisplayed()
        app.onNodeWithText("Portal").assertDoesNotExist()
        // A game opens over the library, which is found again as it was
        app.onNodeWithText("Pokémon Colosseum").performClick()
        app.onNodeWithText("Nintendo GameCube").assertIsDisplayed()
        back()
        app.onNodeWithText("Portal").assertDoesNotExist()
        tab("Bibliothèque").assertIsSelected()
    }

    @Test
    fun `a note written without the server`() {
        signedIn()
        server.stop()
        app.onNodeWithText("Portal").performClick()
        press("Favori")
        app.onNodeWithText("En cours").performScrollTo().performClick()
        app.waitUntil(15_000) { phone.library.value!!.waiting == 2 }
        app.onNodeWithText("En cours").assertIsOn()
        app.onNode(hasSetTextAction()).performScrollTo().performTextInput("Le cube est un mensonge")
        picture("game")
        // Left at once: the note doesn't wait for its moment
        back()
        app.waitUntil(15_000) { phone.library.value!!.waiting == 3 }
        app.waitUntil(15_000) { app.onAllNodes(hasText("Réessayer")).fetchSemanticsNodes().isNotEmpty() }
        picture("home-away")
        server.start()
        app.onNodeWithText("Réessayer").performClick()
        app.waitUntil(15_000) { phone.library.value!!.waiting == 0 }
        assertTrue("Le cube est un mensonge" in runBlocking { server.pc().call("profile", "notes") })
    }

    @Test
    fun `a note from the PC shows in the open page`() {
        signedIn()
        app.onNodeWithText("Portal").performClick()
        picture("game-top")
        runBlocking {
            server.pc().call("profile", "notes", "steam", "400", method = "PUT", body = """{"text":"du PC","updatedAt":"2026-12-30T01:00:00Z"}""")
            phone.sync()
        }
        appears("du PC")
        assertEquals(0, phone.library.value!!.waiting)
    }

    @Test
    fun `back goes home, then leaves`() {
        signedIn()
        tab("Amis").performClick().assertIsSelected()
        app.onNode(hasText("Vos amis", substring = true)).assertIsDisplayed()
        back()
        tab("Accueil").assertIsSelected()
        // Nothing of ours holds the next one: Android leaves the app
        assertFalse(app.activity.onBackPressedDispatcher.hasEnabledCallbacks())
    }

    @Test
    fun `the page stays when the screen turns`() {
        signedIn()
        tab("Mon PC").performClick()
        app.activityRule.scenario.recreate()
        tab("Mon PC").assertIsSelected()
    }
}
