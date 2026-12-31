package io.github.riwayattahtalard.marelle.data

import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient

@Serializable
data class Me(val id: String = "", val username: String = "", val displayName: String = "", val profileImageUrl: String? = null)

/** A month or a year looked back at. */
@Serializable
data class Bilan(
    val year: Int,
    val month: Int? = null,
    val firstDay: String? = null,
    val seconds: Long = 0,
    val days: Int = 0,
    val games: Int = 0,
    val sessions: Int = 0,
    val streak: Int = 0,
    val achievements: Int = 0,
    val bars: List<Long> = emptyList(),
    val top: List<Played> = emptyList(),
    val finished: List<Played> = emptyList(),
)

@Serializable
data class Played(val shop: String, val objectId: String, val title: String = "", val coverImageUrl: String? = null, val seconds: Long = 0)

@Serializable
private data class Snapshot(val version: Int = 0, val updatedAt: String = "", val fileCount: Int = 0, val totalSizeBytes: Long = 0)

@Serializable
private data class Card(val emulator: String = "", val lastUploadedAt: String? = null, val artifactLengthInBytes: Long = 0, val label: String? = null, val fileName: String? = null)

/** A save the server keeps of a game. */
@Serializable
data class Save(val name: String? = null, val at: String, val bytes: Long)

enum class Reach { Unknown, Here, Away, SignedOut }

/** The library on this phone, and its way to the server and back. */
class Repository(
    private val session: Session,
    private val store: Store,
    private val looksOf: suspend (Set<String>) -> Map<String, Look>,
    parent: CoroutineScope,
    /** Changes are left behind: they must go as soon as the server is back. */
    private val sendLater: () -> Unit,
    phone: Remote.Phone,
) {
    private val job = SupervisorJob(parent.coroutineContext[Job])
    private val scope = CoroutineScope(parent.coroutineContext + job + Dispatchers.IO)

    /** The account's PCs, asked through the server. */
    val remote = Remote(session, store, scope, phone)

    private val kept = MutableStateFlow<Library?>(null)
    val library: StateFlow<Library?> = kept
    private val person = MutableStateFlow<Me?>(null)
    val me: StateFlow<Me?> = person
    private val reached = MutableStateFlow(Reach.Unknown)
    val reach: StateFlow<Reach> = reached
    private val busy = MutableStateFlow(false)
    val syncing: StateFlow<Boolean> = busy

    /** Two quick touches are written down in the order they came. */
    private val inOrder = Dispatchers.IO.limitedParallelism(1)
    private val turn = Mutex()
    private val reading = Mutex()

    init {
        scope.launch {
            store.answer(ME)?.let { person.value = json.decodeFromString(it) }
            reload()
        }
    }

    /** Read in turn, or an older look at the store could come last. */
    private suspend fun reload() = reading.withLock { kept.value = store.library() }

    /** Kept here first, whatever the network, then sent. */
    fun change(game: Game, field: Field, value: String) {
        val change = Change(game.shop, game.objectId, field, value, Instant.now().toString())
        scope.launch(inOrder) {
            store.add(change)
            reload()
            sync(pull = false)
        }
    }

    /** Sends the changes, then reads what the server has. True when nothing is left to do. */
    suspend fun sync(pull: Boolean = true): Boolean = scope.async {
        turn.withLock {
            if (pull) busy.value = true
            try {
                send()
                if (pull) receive()
                reached.value = Reach.Here
                true
            } catch (_: SessionOver) {
                reached.value = Reach.SignedOut
                false
            } catch (_: IOException) {
                reached.value = Reach.Away
                false
            } catch (_: Refused) {
                // It answers, but not well: a server that is starting, or full
                reached.value = Reach.Away
                false
            } finally {
                busy.value = false
                if (reached.value == Reach.Away && store.changes().isNotEmpty()) sendLater()
            }
        }
    }.await()

    private suspend fun send() {
        val changes = store.changes()
        try {
            for (change in changes) {
                try {
                    store.settle(change, deliver(change))
                } catch (error: Refused) {
                    // Refused for good (the game left the library): asking again would block the others
                    if (error.status in 400..499 && error.status !in PASSING) store.forget(change) else throw error
                }
            }
        } finally {
            if (changes.isNotEmpty()) reload()
        }
    }

    /** What the server keeps of a note, which may be a later one; null for the rest. */
    private suspend fun deliver(change: Change): String? {
        val game = arrayOf("profile", "games", change.shop, change.objectId)
        when (change.field) {
            Field.Note -> {
                val body = buildJsonObject {
                    put("text", change.value)
                    put("updatedAt", change.at)
                }
                return read<Note>(session.call("profile", "notes", change.shop, change.objectId, method = "PUT", body = body.toString())).text
            }
            Field.Status -> {
                val body = buildJsonObject {
                    put("status", change.value)
                    put("at", change.at)
                }
                session.call(*game, "status", method = "PUT", body = body.toString())
            }
            Field.Favorite -> session.call(*game, if (change.value.toBoolean()) "favorite" else "unfavorite", method = "PUT")
            Field.Pinned -> session.call(*game, if (change.value.toBoolean()) "pin" else "unpin", method = "PUT")
        }
        return null
    }

    private suspend fun receive() {
        // Without a shop, the server leaves out the console games and the ports
        val games = pages(emptyMap()) + pages(mapOf("shop" to CLASSICS))
        val notes = read<List<Note>>(session.call("profile", "notes"))
        store.replace(games.distinctBy { it.key }, notes)
        reload()
        val answer = session.call("profile", "me")
        person.value = read<Me>(answer)
        store.keep(ME, answer)
        store.keep(SYNCED, Instant.now().toString())
        dressPorts(games)
    }

    private suspend fun pages(query: Map<String, Any>): List<Game> = buildList {
        do {
            val page = read<List<Game>>(session.call("profile", "games", query = query + mapOf("take" to PAGE, "skip" to size)))
            addAll(page)
        } while (page.size == PAGE)
    }

    /** Asks the catalogue only when the ports of the library are not the ones it was asked for. */
    private fun dressPorts(games: List<Game>) {
        val ports = games.filter { it.kind == Kind.Port }.map { it.objectId }.sorted()
        val asked = ports.joinToString(" ")
        if (ports.isEmpty() || store.answer(PORTS) == asked) return
        scope.launch {
            try {
                store.replaceLooks(looksOf(ports.toSet()))
                store.keep(PORTS, asked)
                reload()
            } catch (_: IOException) {
                // Their ids stand for their names until the next time
            }
        }
    }

    fun lastSync(): Instant? = store.answer(SYNCED)?.let(Instant::parse)

    /** What was kept, then what the server says. Ends with null when there is neither. */
    private fun <T> keptThenNew(name: String, ask: suspend () -> String, read: (String) -> T): Flow<T?> = flow {
        val old = store.answer(name)?.let(read)
        if (old != null) emit(old)
        try {
            val text = ask()
            val new = read(text)
            store.keep(name, text)
            if (new != old) emit(new)
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            if (old == null) emit(null)
        }
    }.flowOn(Dispatchers.IO)

    fun bilan(year: Int, month: Int): Flow<Bilan?> =
        keptThenNew("bilan:$year:$month", { session.call("profile", "bilan", query = mapOf("year" to year, "month" to month)) }) { read<Bilan>(it) }

    fun saves(game: Game): Flow<List<Save>?> = keptThenNew("saves:${game.key}", {
        val slug = if (game.kind == Kind.Port) mapOf("recompilationSlug" to game.objectId.removePrefix(PORT)) else emptyMap()
        val query = mapOf("shop" to game.shop, "objectId" to game.objectId)
        val files = read<List<Snapshot>>(session.call("profile", "cloud-saves", "snapshots", query = query + slug)).map { Save(null, it.updatedAt, it.totalSizeBytes) }
        val cards = if (game.kind != Kind.Emulation) emptyList() else {
            read<List<Card>>(session.call("profile", "emulation-saves", query = query))
                .mapNotNull { card -> card.lastUploadedAt?.let { Save(card.label ?: card.fileName ?: card.emulator, it, card.artifactLengthInBytes) } }
        }
        json.encodeToString(files + cards)
    }) { read<List<Save>>(it) }

    /** What happens on the server, as long as this isn't cancelled. */
    suspend fun listen(http: OkHttpClient, heard: suspend (Event) -> Unit) = http.listen(
        session,
        connected = { remote.refresh() },
        heard = { event ->
            when (event.event) {
                "devicesChanged" -> remote.refresh()
                // Taken away from another device: the next call says so to the screens
                "deviceRemoved" -> sync()
                else -> heard(event)
            }
        },
    )

    /** Who a friend is, to put a name on what they do. */
    suspend fun nameOf(user: String): String? = try {
        read<Me>(session.call("users", user)).displayName.ifEmpty { null }
    } catch (_: IOException) {
        null
    } catch (_: Refused) {
        null
    }

    /** Once it returns, nothing touches the store any more. */
    suspend fun close() {
        job.cancelAndJoin()
        store.close()
    }

    suspend fun end() = session.end()

    private companion object {
        const val PAGE = 200
        const val ME = "me"
        const val SYNCED = "synced"
        const val PORTS = "ports"

        /** Refusals that pass: too slow, too many. */
        val PASSING = listOf(408, 429)
    }
}
