package io.github.riwayattahtalard.marelle

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.github.takahirom.roborazzi.captureRoboImage
import io.github.riwayattahtalard.marelle.data.Field
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "fr-w411dp-h891dp-xxhdpi", application = TestMarelle::class)
class AccountTest : Screens() {
    @Test
    fun `the way in, from the address to the library`() {
        appears("Adresse du serveur")
        picture("connect")
        val address = app.onNode(hasSetTextAction())
        address.performTextInput("exemple.com")
        app.onNodeWithText("Continuer").performScrollTo().performClick()
        app.onNode(hasText("https", substring = true)).assertIsDisplayed()
        address.performTextReplacement(server.address.removePrefix("http://"))
        app.onNodeWithText("Continuer").performClick()
        appears("Mot de passe")
        app.onNodeWithText("Pseudo ou e-mail").performTextInput("alice")
        app.onNodeWithText("Mot de passe").performTextInput("wrong horse")
        val button = app.onNode(hasText("Se connecter") and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
        button.performClick()
        app.waitUntil(15_000) { app.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)).fetchSemanticsNodes().isNotEmpty() }
        picture("sign-in")
        app.onNodeWithText("Mot de passe").performTextReplacement(PASSWORD)
        button.performClick()
        appears("Reprendre")
        app.onNodeWithText("Hadès").assertDoesNotExist()
    }

    @Test
    fun `a server found nearby is one touch away`() {
        marelle.near = listOf(server.met().copy(host = "salon"))
        appears("salon")
        picture("connect-found")
        app.onNodeWithText("salon").performClick()
        appears("Mot de passe")
        back()
        appears("Adresse du serveur")
    }

    @Test
    fun `the look back, month by month`() {
        signedIn()
        app.onNodeWithText("Ce mois-ci").performScrollTo()
        app.onNode(hasText("Jours", substring = true) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button)).performClick()
        appears("Vos jeux")
        picture("bilan")
        app.onNodeWithText("Année").performClick()
        appears("Vos jeux")
        app.onNodeWithText("Mois").performClick()
        press("Avant")
        appears("Rien sur cette période.")
    }

    @Test
    fun `signing out says what would be lost`() {
        signedIn()
        server.stop()
        runBlocking { phone.change(phone.library.value!!["steam:400"]!!, Field.Note, "x") }
        app.waitUntil(15_000) { phone.library.value!!.waiting == 1 }
        press("Compte")
        picture("account")
        app.onNodeWithText("Se déconnecter").performClick()
        val sure = hasText("Se déconnecter") and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button) and hasAnyAncestor(isDialog())
        // On a busy machine the dialog is there before what it holds
        app.waitUntil(15_000) { app.onAllNodes(sure).fetchSemanticsNodes().isNotEmpty() }
        app.onNode(isDialog()).captureRoboImage("build/screens/sign-out.png")
        app.onNode(sure).performClick()
        appears("Adresse du serveur")
        assertNull(marelle.current.value)
    }
}
