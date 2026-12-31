package io.github.riwayattahtalard.marelle.data

import java.util.Base64
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient

@Serializable
data class Tokens(val accessToken: String, val refreshToken: String)

@Serializable
private data class Fresh(val accessToken: String)

suspend fun OkHttpClient.signIn(server: String, login: String, password: String): Tokens = read(
    ask(
        server.toHttpUrl().newBuilder().addPathSegments("auth/sign-in").build(),
        "POST",
        buildJsonObject {
            put("login", login)
            put("password", password)
        }.toString(),
    ),
)

/** A session opened with the code a PC shows, on this phone's own name. */
suspend fun OkHttpClient.claim(server: String, code: String, name: String, version: String): Tokens = read(
    ask(
        server.toHttpUrl().newBuilder().addPathSegments("auth/pair/claim").build(),
        "POST",
        buildJsonObject {
            put("code", code)
            put("name", name)
            put("version", version)
        }.toString(),
    ),
)

@Serializable
private data class Claims(val device: String? = null)

/** Whether an access token says which device it was given to. */
private fun namesDevice(token: String): Boolean = runCatching {
    read<Claims>(String(Base64.getUrlDecoder().decode(token.split('.')[1]))).device != null
}.getOrDefault(false)

/** The server ended this session: only the password opens another. */
class SessionOver : Exception()

/** Calls to one server, for one account. */
class Session(private val http: OkHttpClient, address: String, tokens: Tokens) {
    private val root = address.toHttpUrl()
    private val refresh = tokens.refreshToken
    private var access = tokens.accessToken
    private val renewing = Mutex()

    private val ended = MutableStateFlow(false)
    val isOver: StateFlow<Boolean> = ended

    private fun url(path: List<String>, query: Map<String, Any>): HttpUrl = root.newBuilder().apply {
        path.forEach(::addPathSegment)
        for ((name, value) in query) addQueryParameter(name, value.toString())
    }.build()

    suspend fun call(vararg path: String, method: String = "GET", body: String? = null, query: Map<String, Any> = emptyMap()): String {
        if (ended.value) throw SessionOver()
        val url = url(path.toList(), query)
        val used = access
        return try {
            http.ask(url, method, body, used)
        } catch (error: Refused) {
            if (error.status != 401) throw error
            http.ask(url, method, body, renewed(used))
        }
    }

    /** A new access token, asked for once when several calls find the old one dead. */
    private suspend fun renewed(dead: String): String = renewing.withLock {
        if (access != dead) return access
        try {
            access = read<Fresh>(http.ask(url(listOf("auth", "refresh"), emptyMap()), "POST", mine())).accessToken
            access
        } catch (error: Refused) {
            // 400: a session this phone could not open
            if (error.status != 401 && error.status != 400) throw error
            ended.value = true
            throw SessionOver()
        }
    }

    /** Says once which device this is; the server ties it to the session. */
    suspend fun beDevice(name: String, version: String) {
        if (ended.value) throw SessionOver()
        renewing.withLock {
            if (namesDevice(access)) return
            val body = buildJsonObject {
                put("refreshToken", refresh)
                put("kind", "phone")
                put("name", name)
                put("version", version)
            }.toString()
            try {
                access = read<Fresh>(http.ask(url(listOf("auth", "device"), emptyMap()), "POST", body)).accessToken
            } catch (error: Refused) {
                if (error.status != 401) throw error
                ended.value = true
                throw SessionOver()
            }
        }
    }

    suspend fun end() {
        http.ask(url(listOf("auth", "sign-out"), emptyMap()), "POST", mine())
    }

    private fun mine() = buildJsonObject { put("refreshToken", refresh) }.toString()
}
