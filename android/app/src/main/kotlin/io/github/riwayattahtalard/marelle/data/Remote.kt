package io.github.riwayattahtalard.marelle.data

import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** A PC or a phone of the account. */
@Serializable
data class Device(
    val id: String,
    val kind: String = "",
    val name: String = "",
    val version: String = "",
    val online: Boolean = false,
    val seenAt: String = "",
    val mine: Boolean = false,
    val remote: Boolean = false,
    /** This phone may ask it things. */
    val allowed: Boolean = false,
    /** The games it can start, as `shop:objectId`. */
    val games: List<String> = emptyList(),
) {
    val isPc get() = kind == "pc"
}

@Serializable
data class Running(val key: String, val title: String? = null, val minutes: Long = 0)

/** [state]: active, extracting, queued, paused or error. */
@Serializable
data class Download(
    val key: String,
    val title: String? = null,
    val state: String = "",
    val progress: Float = 0f,
    val speed: Long? = null,
    val seconds: Long? = null,
)

@Serializable
data class Update(val id: String, val name: String = "", val line: String = "", val ready: Boolean = false, val working: Boolean = false, val progress: Float? = null)

@Serializable
data class Install(val id: String, val name: String = "", val progress: Float? = null)

/** What a PC is doing right now. */
@Serializable
data class Doing(
    val running: List<Running> = emptyList(),
    val downloads: List<Download> = emptyList(),
    val updates: List<Update> = emptyList(),
    val installs: List<Install> = emptyList(),
)

@Serializable
data class Seen(val online: Boolean = false, val state: Doing? = null)

/** How an order goes: sending, waiting, taken, then done, refused, failed, expired or lost. */
@Serializable
data class Answer(val state: String, val reason: String? = null) {
    val isOver get() = state !in GOING
}

private val GOING = setOf("sending", "waiting", "taken")

/** What an order is about: also the name its answer is found under. */
data class Command(val pc: String, val action: String, val game: String = "")

enum class Known { Asking, Yes, Away, OldServer }

/** The account's other devices, through the server. `server/src/devices.ts` answers. */
class Remote(private val session: Session, private val store: Store, private val scope: CoroutineScope, private val phone: Phone) {
    /** What this phone is called on the others. */
    data class Phone(val name: String, val version: String)

    private val found = MutableStateFlow<List<Device>>(emptyList())
    val devices: StateFlow<List<Device>> = found
    private val knowing = MutableStateFlow(Known.Asking)
    val known: StateFlow<Known> = knowing
    private val answers = MutableStateFlow<Map<Command, Answer>>(emptyMap())
    val orders: StateFlow<Map<Command, Answer>> = answers

    init {
        scope.launch {
            // Off until the server says otherwise: a PC seen yesterday may be asleep
            val kept = store.answer(DEVICES)?.let { read<List<Device>>(it) }.orEmpty()
            found.update { now -> now.ifEmpty { kept.map { it.copy(online = false) } } }
        }
    }

    suspend fun refresh() = withContext(Dispatchers.IO) {
        try {
            session.beDevice(phone.name, phone.version)
            val text = session.call("profile", "devices")
            found.value = read(text)
            store.keep(DEVICES, text)
            knowing.value = Known.Yes
        } catch (error: Refused) {
            knowing.value = if (error.status == 404) Known.OldServer else Known.Away
        } catch (_: IOException) {
            lost()
        } catch (_: SessionOver) {
            lost()
        }
    }

    private fun lost() {
        knowing.value = Known.Away
        found.update { devices -> devices.map { it.copy(online = false) } }
    }

    /** Null when it can't be told. */
    suspend fun look(pc: String): Seen? = try {
        read<Seen>(session.call("profile", "devices", pc, "state"))
    } catch (_: IOException) {
        null
    } catch (_: Refused) {
        null
    } catch (_: SessionOver) {
        null
    }

    suspend fun remove(device: String) {
        try {
            session.call("profile", "devices", device, method = "DELETE")
        } catch (_: Refused) {
            // Gone already
        } catch (_: IOException) {
            // Still there: the list says so
        }
        refresh()
    }

    /** One at a time for the same thing: a second touch waits for the first answer. */
    fun ask(order: Command) {
        if (answers.value[order]?.isOver == false) return
        answers.update { it + (order to Answer("sending")) }
        scope.launch {
            val end = try {
                follow(order)
            } catch (error: Refused) {
                Answer("refused", error.code)
            } catch (_: SessionOver) {
                Answer("lost")
            } catch (_: IOException) {
                Answer("lost")
            }
            answers.update { it + (order to end) }
        }
    }

    suspend fun askAndWait(order: Command): Answer {
        session.beDevice(phone.name, phone.version)
        return follow(order)
    }

    private suspend fun follow(order: Command): Answer {
        val id = UUID.randomUUID().toString()
        val body = buildJsonObject {
            put("id", id)
            put("action", order.action)
            if (order.game.isNotEmpty()) {
                put("shop", order.game.substringBefore(':'))
                put("objectId", order.game.substringAfter(':'))
            }
        }.toString()
        // The same id: an order whose answer got lost is not given twice
        var answer = patiently { read<Answer>(session.call("profile", "devices", order.pc, "commands", method = "POST", body = body)) }
        val until = System.nanoTime() + LONGEST_MS * 1_000_000
        while (!answer.isOver && System.nanoTime() < until) {
            answers.update { it + (order to answer) }
            delay(ASK_AGAIN_MS)
            answer = patiently { read<Answer>(session.call("profile", "commands", id)) }
        }
        return if (answer.isOver) answer else Answer("lost")
    }

    private suspend fun <T> patiently(ask: suspend () -> T): T {
        repeat(2) {
            try {
                return ask()
            } catch (_: IOException) {
                delay(ASK_AGAIN_MS)
            }
        }
        return ask()
    }

    fun forget(order: Command) = answers.update { it - order }

    private companion object {
        const val DEVICES = "devices"
        const val ASK_AGAIN_MS = 700L

        /** The PC waits 50 seconds for a game to show up. */
        const val LONGEST_MS = 75_000L
    }
}

/** The PCs this phone may ask, the ones that are on first. */
val List<Device>.pcs get() = filter { it.isPc && it.allowed }.sortedByDescending { it.online }

/** What the code on a PC's screen says: `marelle-pair:<code>@<address>`. */
data class Pairing(val code: String, val address: String)

private val PAIRING = Regex("marelle-pair:([0-9a-f]{32})@(https?://\\S{3,300})")

fun readPairing(text: String): Pairing? = PAIRING.matchEntire(text.trim())?.let { Pairing(it.groupValues[1], it.groupValues[2]) }
