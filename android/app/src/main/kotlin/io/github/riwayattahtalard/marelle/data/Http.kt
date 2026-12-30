package io.github.riwayattahtalard.marelle.data

import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

val json = Json {
    ignoreUnknownKeys = true
    coerceInputValues = true
}

/** The server answered, and said no. A server that says nothing is an [IOException]. */
class Refused(val status: Int, val code: String) : Exception("$status $code")

@Serializable
private data class Failure(val code: String = "")

/** Short on purpose: a server that is off must not hold the screen. */
fun httpClient(): OkHttpClient = OkHttpClient.Builder()
    .connectTimeout(6, TimeUnit.SECONDS)
    .readTimeout(25, TimeUnit.SECONDS)
    .build()

private val JSON = "application/json; charset=utf-8".toMediaType()

suspend fun OkHttpClient.ask(url: HttpUrl, method: String = "GET", body: String? = null, token: String? = null): String =
    withContext(Dispatchers.IO) {
        val sent = body?.toRequestBody(JSON) ?: if (method == "GET") null else "{}".toRequestBody(JSON)
        val request = Request.Builder().url(url).method(method, sent)
        if (token != null) request.header("Authorization", "Bearer $token")
        newCall(request.build()).execute().use { response ->
            val text = response.body.string()
            if (!response.isSuccessful) {
                throw Refused(response.code, runCatching { json.decodeFromString<Failure>(text).code }.getOrDefault(""))
            }
            text
        }
    }

/** An answer that isn't what the server promises counts as no answer. */
inline fun <reified T> read(text: String): T = try {
    json.decodeFromString<T>(text)
} catch (error: SerializationException) {
    throw IOException("unreadable answer", error)
}
