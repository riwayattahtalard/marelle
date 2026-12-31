package io.github.riwayattahtalard.marelle.data

import java.io.IOException
import kotlin.random.Random
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/** Something that just happened, as the server tells it. */
@Serializable
data class Event(val event: String = "", val payload: JsonObject = JsonObject(emptyMap())) {
    fun text(name: String) = (payload[name] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
}

@Serializable
private data class Way(val token: String, val url: String)

/** Listens as long as it isn't cancelled: only while the app is on the screen. */
suspend fun OkHttpClient.listen(session: Session, connected: suspend () -> Unit, heard: suspend (Event) -> Unit) {
    var tries = 0
    while (true) {
        try {
            val way = read<Way>(session.call("auth", "realtime", method = "POST"))
            hear(way) { event ->
                tries = 0
                if (event == null) connected() else heard(event)
            }
        } catch (_: SessionOver) {
            return
        } catch (_: Refused) {
            // Busy, or starting: later
        } catch (_: IOException) {
            // No network: later
        }
        // A little apart, so a server that comes back isn't asked by everybody at once
        delay((1000L shl minOf(tries++, 5)) + Random.nextLong(500))
    }
}

/** Null: the line is open. Returns when it is cut. */
private suspend fun OkHttpClient.hear(way: Way, heard: suspend (Event?) -> Unit) = coroutineScope {
    val events = Channel<Event?>(64)
    val over = CompletableDeferred<Unit>()
    val request = Request.Builder().url(way.url.replaceFirst("ws", "http")).header("Authorization", "Bearer ${way.token}").build()
    val socket = newWebSocket(
        request,
        object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                events.trySend(null)
            }
            override fun onMessage(webSocket: WebSocket, text: String) {
                runCatching { json.decodeFromString<Event>(text) }.onSuccess { events.trySend(it) }
            }
            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
                over.complete(Unit)
            }
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                over.complete(Unit)
            }
        },
    )
    val reader = launch { for (event in events) heard(event) }
    try {
        over.await()
    } finally {
        socket.cancel()
        reader.cancel()
    }
}
