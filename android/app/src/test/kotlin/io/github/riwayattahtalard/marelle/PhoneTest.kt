package io.github.riwayattahtalard.marelle

import android.content.Context
import android.util.JsonReader
import androidx.test.core.app.ApplicationProvider
import androidx.work.ListenableWorker
import androidx.work.WorkManager
import androidx.work.testing.TestListenableWorkerBuilder
import io.github.riwayattahtalard.marelle.data.Field
import io.github.riwayattahtalard.marelle.data.Look
import io.github.riwayattahtalard.marelle.data.NotMarelle
import io.github.riwayattahtalard.marelle.data.PlayStatus
import io.github.riwayattahtalard.marelle.data.Reach
import io.github.riwayattahtalard.marelle.data.Refused
import io.github.riwayattahtalard.marelle.data.Repository
import io.github.riwayattahtalard.marelle.data.Session
import io.github.riwayattahtalard.marelle.data.SessionOver
import io.github.riwayattahtalard.marelle.data.Tokens
import io.github.riwayattahtalard.marelle.data.httpClient
import io.github.riwayattahtalard.marelle.data.meet
import io.github.riwayattahtalard.marelle.data.nearby
import io.github.riwayattahtalard.marelle.data.readLooks
import io.github.riwayattahtalard.marelle.data.signIn
import com.sun.net.httpserver.HttpServer
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.time.Instant
import java.time.YearMonth
import java.time.ZoneOffset
import kotlin.concurrent.thread
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The phone and a real server, without the screens. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = TestMarelle::class)
class PhoneTest {
    @get:Rule
    val server = TestServer()

    private val app = ApplicationProvider.getApplicationContext<TestMarelle>()
    private val phone get() = app.current.value!!.second

    private fun run(test: suspend () -> Unit) = runBlocking { withTimeout(40_000) { test() } }

    private suspend fun signIn(login: String = "alice") {
        app.signIn(server.met(), login, PASSWORD)
        assertTrue(phone.sync())
    }

    private suspend fun Repository.game(key: String) = library.first { it?.get(key) != null }!![key]!!
    private suspend fun waiting(count: Int) = phone.library.first { it?.waiting == count }!!
    private suspend fun Session.notes() = call("profile", "notes")

    @Test
    fun `the library arrives, and stays without the server`() = run {
        signIn()
        phone.library.first { it?.get("launchbox:ext_zelda-64")?.title == "Zelda 64: Recompiled" }
        val games = phone.library.value!!
        assertEquals(8, games.games.size)
        assertEquals("Portal", games["steam:400"]!!.title)
        assertEquals("Sony Playstation 2", games["launchbox:7"]!!.platform)
        assertEquals("Sonic Unleashed", games["launchbox:ext_sonic-unleashed"]!!.title)
        assertEquals("alice", phone.me.value!!.username)
        val month = YearMonth.now(ZoneOffset.UTC)
        val bilan = phone.bilan(month.year, month.monthValue).last()!!
        assertTrue(bilan.seconds > 0)
        assertEquals(listOf(48_200L), phone.saves(games["steam:400"]!!).last()!!.map { it.bytes })

        server.stop()
        app.restart()
        assertEquals("Portal", phone.game("steam:400").title)
        assertFalse(phone.sync())
        assertEquals(Reach.Away, phone.reach.value)
        assertEquals(8, phone.library.value!!.games.size)
        assertEquals(bilan, phone.bilan(month.year, month.monthValue).last())
        assertNull(phone.bilan(2020, 1).last())
        assertEquals(1, phone.saves(games["steam:400"]!!).last()!!.size)
    }

    @Test
    fun `what is changed without the server reaches the PC later`() = run {
        signIn()
        server.stop()
        val game = phone.game("steam:400")
        phone.change(game, Field.Note, "first words")
        waiting(1)
        phone.change(game, Field.Note, "Le code du coffre : 451")
        phone.change(game, Field.Status, PlayStatus.Playing.word)
        phone.change(game, Field.Favorite, "true")
        phone.change(game, Field.Pinned, "true")
        val meanwhile = waiting(4)
        assertEquals("Le code du coffre : 451", meanwhile.notes["steam:400"])
        assertTrue(meanwhile["steam:400"]!!.isFavorite)

        // Android stops the app; its worker is what sends them
        app.restart()
        waiting(4)
        val worker = TestListenableWorkerBuilder<SendWorker>(app).build()
        assertEquals(ListenableWorker.Result.retry(), worker.doWork())
        assertEquals(1, WorkManager.getInstance(app).getWorkInfosForUniqueWork("send").get().size)
        server.start()
        assertEquals(ListenableWorker.Result.success(), TestListenableWorkerBuilder<SendWorker>(app).build().doWork())

        waiting(0)
        val pc = server.pc()
        assertTrue(pc.notes(), "Le code du coffre : 451" in pc.notes())
        val onPc = pc.call("profile", "games", "steam", "400")
        for (part in listOf("\"playStatus\":\"playing\"", "\"isFavorite\":true", "\"isPinned\":true")) assertTrue(onPc, part in onPc)
        // Nothing jumps back on the phone while the library is read again
        assertEquals(PlayStatus.Playing, phone.game("steam:400").status)
        assertTrue(phone.sync())
        assertEquals(PlayStatus.Playing, phone.game("steam:400").status)
        assertEquals("Le code du coffre : 451", phone.library.value!!.notes["steam:400"])
    }

    @Test
    fun `the later of two notes wins, and what the PC changes comes`() = run {
        signIn()
        val pc = server.pc()
        server.stop()
        phone.change(phone.game("steam:400"), Field.Note, "from the phone")
        waiting(1)
        server.start()
        val later = Instant.now().plusSeconds(20).toString()
        pc.call("profile", "notes", "steam", "400", method = "PUT", body = """{"text":"from the PC","updatedAt":"$later"}""")
        pc.call("profile", "games", "steam", "620", "status", method = "PUT", body = """{"status":"finished","at":"$later"}""")
        assertTrue(phone.sync())
        assertEquals("from the PC", phone.library.value!!.notes["steam:400"])
        assertEquals(0, phone.library.value!!.waiting)
        assertEquals(PlayStatus.Finished, phone.game("steam:620").status)
        assertTrue("from the PC" in pc.notes())
    }

    @Test
    fun `a change of a game that left the library holds nothing up`() = run {
        signIn()
        server.stop()
        phone.change(phone.game("steam:10"), Field.Status, PlayStatus.Abandoned.word)
        phone.change(phone.game("steam:400"), Field.Note, "still sent")
        waiting(2)
        server.start()
        val pc = server.pc()
        pc.call("profile", "games", "row-10", method = "DELETE")
        assertTrue(phone.sync())
        assertEquals(0, phone.library.value!!.waiting)
        assertNull(phone.library.value!!["steam:10"])
        assertTrue("still sent" in pc.notes())
    }

    @Test
    fun `a session is renewed, then ends with the server's word`() = run {
        val http = httpClient()
        val tokens = http.signIn(server.address, "alice", PASSWORD)
        val session = Session(http, server.address, Tokens("dead", tokens.refreshToken))
        assertTrue("alice" in session.call("profile", "me"))
        session.end()
        val after = Session(http, server.address, Tokens("dead", tokens.refreshToken))
        assertThrows(SessionOver::class.java) { runBlocking { after.call("profile", "me") } }
        assertTrue(after.isOver.value)
        // A session the phone lost the key of
        assertThrows(SessionOver::class.java) { runBlocking { Session(http, server.address, Tokens("", "")).call("profile", "me") } }
        val wrong = assertThrows(Refused::class.java) { runBlocking { http.signIn(server.address, "alice", "wrong horse") } }
        assertEquals(401, wrong.status)
    }

    @Test
    fun `signing out leaves nothing, and accounts stay apart`() = run {
        signIn()
        val kept = app.getSharedPreferences("account", Context.MODE_PRIVATE)
        assertEquals(1, app.databaseList().count { it.endsWith(".db") })
        app.signOut()
        assertNull(app.current.value)
        assertTrue(kept.all.isEmpty())
        while (app.databaseList().isNotEmpty()) Thread.sleep(20)

        signIn("bob")
        assertEquals("bob", phone.me.value!!.username)
        assertEquals(0, phone.library.value!!.games.size)
    }

    @Test
    fun `a server is found, and nothing else is taken for one`() = run {
        val home = InetAddress.getByName("127.0.0.1")
        val real = server.met()
        DatagramSocket(0, home).use { voice ->
            thread(isDaemon = true) {
                val question = DatagramPacket(ByteArray(100), 100)
                runCatching {
                    while (true) {
                        voice.receive(question)
                        val port = server.address.substringAfterLast(':')
                        for (answer in listOf("rubbish", """{"name":"other","id":"x","port":$port}""", """{"name":"marelle-server","id":"${real.id}","port":$port,"host":"salon"}""")) {
                            voice.send(DatagramPacket(answer.toByteArray(), answer.length, question.socketAddress))
                        }
                    }
                }
            }
            assertEquals(listOf(real.copy(host = "salon")), httpClient().nearby(voice.localPort, listOf(home)))
        }
        val other = HttpServer.create(InetSocketAddress(home, 0), 0)
        other.createContext("/") { exchange ->
            exchange.sendResponseHeaders(200, 0)
            exchange.responseBody.use { it.write("<html>a router</html>".toByteArray()) }
        }
        other.start()
        try {
            assertThrows(NotMarelle::class.java) { runBlocking { httpClient().meet("http://127.0.0.1:${other.address.port}".toHttpUrl()) } }
        } finally {
            other.stop(0)
        }
    }

    @Test
    fun `the catalogue gives the looks of the ports asked for`() {
        val text = """{"version":3,"apps":[{"id":"a","name":"A","cover":"img/a.png","tags":["x",{"y":1}]},{"id":"b","name":"B"},{"name":"no id"},{"id":"c","name":null,"cover":""}]}"""
        val looks = readLooks(JsonReader(text.reader()), setOf("ext_a", "ext_c")) { "https://site/$it" }
        assertEquals(mapOf("ext_a" to Look("A", "https://site/img/a.png"), "ext_c" to Look("C")), looks)
    }
}
