package io.github.riwayattahtalard.marelle.data

import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.SocketTimeoutException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

/** A Marelle server that answered. */
data class Server(val address: String, val id: String, val version: String, val host: String = "")

/** Something answers there, but it is no Marelle server. */
class NotMarelle : Exception()

@Serializable
private data class Hello(val name: String = "", val id: String = "", val version: String = "")

private val ID = Regex("[A-Za-z0-9]{1,32}")

/** Asks an address who it is, before any password is typed. */
suspend fun OkHttpClient.meet(url: HttpUrl): Server {
    val hello = try {
        read<Hello>(ask(url))
    } catch (_: Refused) {
        throw NotMarelle()
    } catch (error: IOException) {
        if (error.message == "unreadable answer") throw NotMarelle() else throw error
    }
    // The id names a file of this phone
    if (hello.name != "marelle-server" || !ID.matches(hello.id)) throw NotMarelle()
    return Server(url.toString().trimEnd('/'), hello.id, hello.version)
}

/** The first server that lets a phone sign in. */
private val FIRST = listOf(0, 5, 0)

fun isTooOld(version: String): Boolean {
    val parts = version.split('.').map { it.toIntOrNull() ?: 0 }
    for ((have, need) in parts.zip(FIRST)) if (have != need) return have < need
    return parts.size < FIRST.size
}

private const val DISCOVERY = 47631
private const val QUESTION = "marelle-server?"
private const val WAIT_MS = 1600L

@Serializable
private data class Here(val name: String = "", val id: String = "", val port: Int = 0, val host: String = "")

/** The servers of the home network. `server/src/discovery.ts` answers. */
suspend fun OkHttpClient.nearby(port: Int = DISCOVERY, places: List<InetAddress> = broadcasts()): List<Server> {
    val heard = withContext(Dispatchers.IO) { listen(port, places) }
    return coroutineScope {
        heard.map { (from, here) ->
            async {
                val url = HttpUrl.Builder().scheme("http").host(from).port(here.port).build()
                runCatching { meet(url) }.getOrNull()?.takeIf { it.id == here.id }?.copy(host = here.host)
            }
        }.awaitAll().filterNotNull().distinctBy { it.id }
    }
}

private fun listen(port: Int, places: List<InetAddress>): Map<String, Here> {
    val heard = LinkedHashMap<String, Here>()
    try {
        DatagramSocket().use { socket ->
            socket.broadcast = true
            val question = QUESTION.toByteArray()
            val start = System.nanoTime()
            fun passed() = (System.nanoTime() - start) / 1_000_000
            var asked = 0
            val buffer = ByteArray(1024)
            while (passed() < WAIT_MS) {
                // Asked again halfway: such a message can get lost
                if (asked == 0 || (asked == 1 && passed() > WAIT_MS / 2)) {
                    asked++
                    for (place in places) runCatching { socket.send(DatagramPacket(question, question.size, InetSocketAddress(place, port))) }
                }
                socket.soTimeout = 200
                val packet = DatagramPacket(buffer, buffer.size)
                try {
                    socket.receive(packet)
                } catch (_: SocketTimeoutException) {
                    continue
                }
                val here = runCatching { json.decodeFromString<Here>(String(packet.data, 0, packet.length)) }.getOrNull() ?: continue
                val from = packet.address.hostAddress ?: continue
                if (here.name == "marelle-server" && here.port in 1..65535 && isHome(from)) heard[from] = here
            }
        }
    } catch (_: IOException) {
        // No network, or not allowed on it: the address can still be typed
    }
    return heard
}

private fun broadcasts(): List<InetAddress> = buildSet {
    add(InetAddress.getByName("255.255.255.255"))
    runCatching {
        for (network in NetworkInterface.getNetworkInterfaces()) {
            if (network.isUp && !network.isLoopback) network.interfaceAddresses.mapNotNullTo(this) { it.broadcast }
        }
    }
}.toList()
