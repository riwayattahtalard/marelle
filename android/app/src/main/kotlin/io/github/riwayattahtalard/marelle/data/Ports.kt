package io.github.riwayattahtalard.marelle.data

import android.util.JsonReader
import android.util.JsonToken
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

private val CATALOG = "https://recomplauncher.com/pc-catalog-web.json".toHttpUrl()

/** The names and pictures of the ports in [wanted], read as the catalogue arrives: whole, it weighs too much for a small phone. */
suspend fun OkHttpClient.portLooks(wanted: Set<String>, from: HttpUrl = CATALOG): Map<String, Look> = withContext(Dispatchers.IO) {
    newCall(Request.Builder().url(from).build()).execute().use { response ->
        if (!response.isSuccessful) throw IOException("catalogue: ${response.code}")
        try {
            readLooks(JsonReader(response.body.charStream()), wanted) { from.resolve(it)?.toString() }
        } catch (error: IllegalStateException) {
            throw IOException("catalogue", error)
        }
    }
}

internal fun readLooks(reader: JsonReader, wanted: Set<String>, address: (String) -> String?): Map<String, Look> = buildMap {
    reader.beginObject()
    while (reader.hasNext()) {
        if (reader.nextName() != "apps") {
            reader.skipValue()
            continue
        }
        reader.beginArray()
        while (reader.hasNext()) {
            val app = HashMap<String, String>()
            reader.beginObject()
            while (reader.hasNext()) {
                val name = reader.nextName()
                if (name in FIELDS && reader.peek() == JsonToken.STRING) app[name] = reader.nextString() else reader.skipValue()
            }
            reader.endObject()
            val id = PORT + (app["id"] ?: continue)
            if (id !in wanted) continue
            fun picture(name: String) = app[name]?.takeIf { it.isNotEmpty() }?.let(address)
            put(id, Look(app["name"] ?: portName(id), picture("cover"), picture("hero"), picture("icon")))
        }
        reader.endArray()
    }
    reader.endObject()
}

private val FIELDS = setOf("id", "name", "cover", "hero", "icon")
