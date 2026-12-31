package io.github.riwayattahtalard.marelle

import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.TestListenableWorkerBuilder
import androidx.work.workDataOf
import com.google.zxing.BarcodeFormat
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.qrcode.QRCodeWriter
import io.github.riwayattahtalard.marelle.data.Answer
import io.github.riwayattahtalard.marelle.data.Command
import io.github.riwayattahtalard.marelle.data.Device
import io.github.riwayattahtalard.marelle.data.Doing
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Known
import io.github.riwayattahtalard.marelle.data.Pairing
import io.github.riwayattahtalard.marelle.data.Reach
import io.github.riwayattahtalard.marelle.data.Running
import io.github.riwayattahtalard.marelle.data.pcs
import io.github.riwayattahtalard.marelle.data.readPairing
import io.github.riwayattahtalard.marelle.ui.pairWith
import io.github.riwayattahtalard.marelle.ui.readCode
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The phone, a real server, and a PC that follows orders. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "fr", application = TestMarelle::class)
class RemoteTest {
    @get:Rule
    val server = TestServer()

    private val app = ApplicationProvider.getApplicationContext<TestMarelle>()
    private val phone get() = app.current.value!!.second
    private val remote get() = phone.remote
    private val pc = TestPc(server, listOf("steam:400"))

    @After
    fun off() = pc.stop()

    private fun run(test: suspend () -> Unit) = runBlocking { withTimeout(40_000) { test() } }

    private suspend fun together() {
        app.signIn(server.met(), "alice", PASSWORD)
        pc.start()
        remote.refresh()
        pc.allowPhones()
        remote.refresh()
    }

    @Test
    fun `the code of a PC signs the phone in, once`() = run {
        pc.start()
        val code = pc.code()
        assertNull(app.pairWith(Pairing(code, server.address)))
        assertTrue(phone.sync())
        assertEquals("alice", phone.me.value!!.username)
        remote.refresh()
        assertEquals(Known.Yes, remote.known.value)
        assertEquals(2, remote.devices.value.size)
        // In the account, but the PC hasn't said yes
        assertTrue(remote.devices.value.pcs.isEmpty())
        assertEquals(R.string.scan_expired, app.pairWith(Pairing(code, server.address))!!.first)
        assertEquals(R.string.server_exposed, app.pairWith(Pairing(code, "http://8.8.8.8"))!!.first)
        // The session kept on the phone is the one the code opened
        app.restart()
        assertTrue(phone.sync())
        remote.refresh()
        assertEquals(2, remote.devices.value.size)
    }

    @Test
    fun `an order is followed once, and its answer comes back`() = run {
        app.signIn(server.met(), "alice", PASSWORD)
        pc.start()
        val launch = Command(pc.id, "launch", "steam:400")
        remote.refresh()
        remote.ask(launch)
        val refused = remote.orders.first { it[launch]?.isOver == true }[launch]!!
        assertEquals(Answer("refused", "device/not-allowed"), refused)
        assertTrue(pc.orders.isEmpty())
        remote.forget(launch)

        pc.allowPhones()
        remote.refresh()
        assertEquals(listOf("steam:400"), remote.devices.value.pcs.single().games)
        remote.ask(launch)
        remote.ask(launch)
        assertEquals("done", remote.orders.first { it[launch]?.isOver == true }[launch]!!.state)
        assertEquals(listOf("launch:steam:400"), pc.orders)

        pc.answer = Answer("refused", "busy")
        assertEquals(pc.answer, remote.askAndWait(Command(pc.id, "update-all")))
        assertEquals("update-all", pc.orders.last())

        pc.doing = Doing(running = listOf(Running("steam:400", "Portal", 12)))
        while (remote.look(pc.id)?.state != pc.doing) delay(50)

        pc.stop()
        while (remote.look(pc.id)?.online != false) delay(50)
        remote.ask(launch.copy(action = "close"))
        assertEquals("device/away", remote.orders.first { it[launch.copy(action = "close")]?.isOver == true }[launch.copy(action = "close")]!!.reason)
    }

    @Test
    fun `without the server the PCs are known, but off`() = run {
        together()
        assertTrue(remote.devices.value.pcs.single().online)
        server.stop()
        remote.refresh()
        assertEquals(Known.Away, remote.known.value)
        assertFalse(remote.devices.value.pcs.single().online)
        app.restart()
        assertFalse(remote.devices.first { it.isNotEmpty() }.pcs.single().online)
        remote.ask(Command(pc.id, "launch", "steam:400"))
        assertEquals(Answer("lost"), remote.orders.first { all -> all.values.any { it.isOver } }.values.single())
    }

    @Test
    fun `a phone taken away from the PC is signed out at once`() = runBlocking {
        withTimeout(40_000) {
            together()
            val hearing = launch { phone.listen(app.http) {} }
            val mine = remote.devices.value.single { it.mine }
            while (!remote.devices.value.single { it.mine }.online) {
                remote.refresh()
                delay(50)
            }
            pc.session.call("profile", "devices", mine.id, method = "DELETE")
            phone.reach.first { it == Reach.SignedOut }
            hearing.cancel()
        }
    }

    @Test
    fun `the widget starts the last game on the PC that has it`() = run {
        together()
        phone.sync()
        val game = phone.library.value!!["steam:400"]!!
        fun shown(game: Game?, pc: String?, said: String? = null): View = ResumeWidget.face(app, game, pc, said, null).apply(app, FrameLayout(app))
        val ready = shown(game, "Salon")
        assertEquals("Portal", ready.findViewById<TextView>(R.id.resume_title).text)
        assertEquals(View.VISIBLE, ready.findViewById<View>(R.id.resume_launch).visibility)
        assertEquals("Reprendre", ready.findViewById<TextView>(R.id.resume_words).text)
        assertEquals(View.GONE, shown(game, null).findViewById<View>(R.id.resume_launch).visibility)
        assertEquals(View.GONE, shown(null, null).findViewById<View>(R.id.resume_words).visibility)

        suspend fun touch(key: String?) {
            TestListenableWorkerBuilder<ResumeWorker>(app)
                .setInputData(workDataOf(ResumeWidget.LAUNCH to key)).build().doWork()
        }
        touch(null)
        assertTrue(pc.orders.isEmpty())
        // Another game took its place since: not started in its stead
        touch("steam:620")
        assertTrue(pc.orders.isEmpty())
        touch("steam:400")
        assertEquals(listOf("launch:steam:400"), pc.orders)
    }

    @Test
    fun `the code is read from a picture, and only ours is followed`() {
        val text = "marelle-pair:0123456789abcdef0123456789abcdef@http://192.168.1.20:3000"
        val size = 300
        val squares = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size)
        val pixels = IntArray(size * size) { if (squares[it % size, it / size]) 0xFF000000.toInt() else -1 }
        assertEquals(text, readCode(RGBLuminanceSource(size, size, pixels)))
        assertNull(readCode(RGBLuminanceSource(size, size, IntArray(size * size) { -1 })))
        assertEquals(Pairing("0123456789abcdef0123456789abcdef", "http://192.168.1.20:3000"), readPairing(text))
        for (other in listOf("https://example.com", "marelle-pair:123@http://a.b", text.replace("http:", "file:"), "x$text", "$text and more")) assertNull(other, readPairing(other))
    }

    @Test
    fun `the PCs that are on come first`() {
        val devices = listOf(
            Device("a", "pc", allowed = true), Device("b", "pc", online = true, allowed = true),
            Device("c", "pc", online = true), Device("d", "phone", online = true, allowed = true),
        )
        assertEquals(listOf("b", "a"), devices.pcs.map { it.id })
    }
}
