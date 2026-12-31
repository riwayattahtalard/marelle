package io.github.riwayattahtalard.marelle

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import io.github.riwayattahtalard.marelle.data.Answer
import io.github.riwayattahtalard.marelle.data.Doing
import io.github.riwayattahtalard.marelle.data.Download
import io.github.riwayattahtalard.marelle.data.Install
import io.github.riwayattahtalard.marelle.data.Running
import io.github.riwayattahtalard.marelle.data.Update
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "fr-w411dp-h891dp-xxhdpi", application = TestMarelle::class)
class PcTest : Screens() {
    private val pc by lazy { TestPc(server, listOf("steam:400", "steam:620", "launchbox:7")) }

    @After
    fun off() = pc.stop()

    private fun ordered(order: String) = app.waitUntil("$order is followed", 15_000) { order in pc.orders }

    private fun together() {
        signedIn()
        runBlocking {
            phone.remote.refresh()
            pc.start()
            pc.allowPhones()
        }
    }

    @Test
    fun `what the PC does shows, and it is told what to do`() {
        pc.doing = Doing(
            running = listOf(Running("steam:400", "Portal", 72)),
            downloads = listOf(
                Download("steam:10", "Counter-Strike", "active", 0.42f, 8_400_000, 1500),
                Download("epic:hades", "Hadès", "queued", 0.1f),
            ),
            updates = listOf(Update("zelda-64", "Zelda 64: Recompiled", "1.2.0 → 1.2.1", true), Update("sonic", "Sonic Unleashed", "1.0 → 1.1", true)),
            installs = listOf(Install("mario", "Super Mario 64", null)),
        )
        together()
        tab("Mon PC").performClick()
        appears("Téléchargements")
        app.onAllNodesWithText("Salon").onFirst().assertIsDisplayed()
        picture("pc")
        app.onNodeWithText("Pause").performScrollTo().performClick()
        ordered("download-pause:steam:10")
        // Closing takes a second press, and not a bounce of the first
        app.onNodeWithText("Fermer le jeu").performScrollTo().performClick()
        val sure = app.onNodeWithText("Ce qui n'est pas enregistré est perdu. Fermer ?")
        sure.performClick()
        assertEquals(listOf("download-pause:steam:10"), pc.orders)
        app.mainClock.advanceTimeBy(700)
        sure.performClick()
        ordered("close:steam:400")
        app.onNodeWithText("Tout mettre à jour").performScrollTo()
        picture("pc-updates")
        app.onNodeWithText("Tout mettre à jour").performClick()
        ordered("update-all")
        app.onNodeWithText("Vos appareils").performScrollTo()
        app.onNodeWithText("Ce téléphone", substring = true).performScrollTo()
        picture("pc-devices")
    }

    @Test
    fun `a game is started from its page, and a refusal is told`() {
        together()
        app.onNodeWithText("Portal").performClick()
        appears("Sur votre PC")
        app.waitUntil(15_000) { app.onAllNodesWithText("Lancer").fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText("Lancer").performScrollTo()
        picture("game-pc")
        app.onNodeWithText("Lancer").performClick()
        ordered("launch:steam:400")
        pc.answer = Answer("refused", "busy")
        appears("Lancer")
        app.onNodeWithText("Lancer").performClick()
        appears("Un autre jeu tourne sur ce PC. Fermez-le d'abord.")
        picture("game-pc-busy")
        // Moonlight opens on the PC and the game Sunshine knows
        pc.answer = Answer("done", "Portal (RTX)")
        app.onNodeWithText("Jouer ici").performClick()
        ordered("stream:steam:400")
        app.waitUntil(15_000) {
            app.runOnIdle { shadowOf(app.activity).peekNextStartedActivity() }?.getStringExtra("AppName") == "Portal (RTX)"
        }
    }

    @Test
    fun `a port the PC doesn't have is installed there`() {
        together()
        tab("Bibliothèque").performClick()
        app.onNodeWithText("Zelda 64: Recompiled").performClick()
        appears("Y installer")
        app.onNodeWithText("Y installer").performScrollTo()
        picture("game-pc-install")
        app.onNodeWithText("Y installer").performClick()
        ordered("install:launchbox:ext_zelda-64")
    }

    @Test
    fun `it says why no PC can be asked`() {
        signedIn()
        tab("Mon PC").performClick()
        app.waitUntil(15_000) { app.onAllNodes(hasText("Aucun PC pour l'instant", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        picture("pc-none")
        // The phone hears it without being asked to look
        runBlocking { pc.start() }
        app.waitUntil(15_000) { app.onAllNodes(hasText("pas encore le droit", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        picture("pc-not-allowed")
        runBlocking { pc.allowPhones() }
        appears("Prêts sur ce PC")
    }

    @Test
    fun `the camera is asked for only when it is needed`() {
        appears("Scanner le code de mon PC")
        app.onNodeWithText("Scanner le code de mon PC").performScrollTo().performClick()
        app.onNodeWithText("Autoriser l'appareil photo").assertIsDisplayed()
        picture("scan")
        back()
        app.onAllNodesWithText("Scanner le code de mon PC").onFirst().assertExists()
    }
}
