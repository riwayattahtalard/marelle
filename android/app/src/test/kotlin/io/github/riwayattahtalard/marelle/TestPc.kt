package io.github.riwayattahtalard.marelle

import io.github.riwayattahtalard.marelle.data.Answer
import io.github.riwayattahtalard.marelle.data.Device
import io.github.riwayattahtalard.marelle.data.Doing
import io.github.riwayattahtalard.marelle.data.Session
import io.github.riwayattahtalard.marelle.data.Tokens
import io.github.riwayattahtalard.marelle.data.httpClient
import io.github.riwayattahtalard.marelle.data.json
import io.github.riwayattahtalard.marelle.data.listen
import io.github.riwayattahtalard.marelle.data.read
import io.github.riwayattahtalard.marelle.data.signIn
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

@Serializable
private data class Taken(val action: String, val shop: String? = null, val objectId: String? = null)

@Serializable
private data class Code(val code: String)

@Serializable
private data class Entered(val id: String, val accessToken: String)

/** What the app does on a PC, as far as the server sees: signed in as alice, it follows orders. */
class TestPc(private val server: TestServer, private val games: List<String>) {
    private val http = httpClient()
    private var scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    lateinit var session: Session
        private set
    lateinit var id: String
        private set
    val orders = CopyOnWriteArrayList<String>()

    @Volatile
    var answer = Answer("done")

    @Volatile
    var doing = Doing()

    suspend fun start() {
        val tokens = http.signIn(server.address, "alice", PASSWORD)
        val body = """{"refreshToken":"${tokens.refreshToken}","kind":"pc","name":"Salon","version":"5.0.21"}"""
        val request = Request.Builder().url("${server.address}/auth/device").post(body.toRequestBody("application/json".toMediaType())).build()
        val entered = read<Entered>(http.newCall(request).execute().use { it.body.string() })
        id = entered.id
        session = Session(http, server.address, Tokens(entered.accessToken, tokens.refreshToken))
        val open = CompletableDeferred<Unit>()
        scope.launch {
            http.listen(session, { open.complete(Unit) }) { event ->
                when (event.event) {
                    "deviceWatch" -> session.call("profile", "devices", "mine", "state", method = "PUT", body = json.encodeToString(doing))
                    "deviceCommand" -> follow(event.text("id")!!)
                }
            }
        }
        open.await()
        session.call("profile", "devices", "mine", method = "PUT", body = buildJsonObject { putJsonArray("games") { games.forEach(::add) } }.toString())
    }

    private suspend fun follow(id: String) {
        val order = read<Taken>(session.call("profile", "commands", id, "take", method = "POST"))
        orders += listOfNotNull(order.action, order.shop, order.objectId).joinToString(":")
        session.call("profile", "commands", id, method = "PUT", body = json.encodeToString(answer))
    }

    /** What ticking the phones on the PC does. */
    suspend fun allow(vararg phones: String) {
        val body = buildJsonObject {
            put("remote", true)
            putJsonArray("allowed") { phones.forEach(::add) }
        }
        session.call("profile", "devices", "mine", method = "PUT", body = body.toString())
    }

    suspend fun allowPhones() = allow(*read<List<Device>>(session.call("profile", "devices")).filter { !it.isPc }.map { it.id }.toTypedArray())
    suspend fun code(): String = read<Code>(session.call("auth", "pair", method = "POST")).code

    fun stop() = scope.cancel()
}
