package io.github.riwayattahtalard.marelle

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import com.github.takahirom.roborazzi.captureRoboImage
import kotlinx.coroutines.runBlocking
import org.junit.Rule

/** The real activity and a real server, without a phone. The pictures land in `build/screens`. */
abstract class Screens {
    @get:Rule(order = 0)
    val server = TestServer()

    @get:Rule(order = 1)
    val app = createAndroidComposeRule<MainActivity>()

    protected val marelle get() = app.activity.application as TestMarelle
    protected val phone get() = marelle.current.value!!.second

    protected fun tab(name: String) = app.onNode(hasText(name) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab))
    protected fun picture(name: String) = app.onRoot().captureRoboImage("build/screens/$name.png")
    protected fun appears(text: String) = app.waitUntil("« $text » appears", 15_000) { app.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }
    protected fun press(sign: String) = app.onNodeWithContentDescription(sign).performClick()
    protected fun back() = app.runOnUiThread { app.activity.onBackPressedDispatcher.onBackPressed() }

    protected fun signedIn() {
        runBlocking { marelle.signIn(server.met(), "alice", PASSWORD) }
        appears("Reprendre")
        app.waitUntil(15_000) { !phone.syncing.value }
    }
}
