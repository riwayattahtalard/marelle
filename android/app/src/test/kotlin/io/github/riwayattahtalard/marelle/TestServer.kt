package io.github.riwayattahtalard.marelle

import android.graphics.Color
import androidx.work.WorkManager
import androidx.work.testing.WorkManagerTestInitHelper
import coil3.ColorImage
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.decode.DataSource
import coil3.intercept.Interceptor
import coil3.request.SuccessResult
import io.github.riwayattahtalard.marelle.data.Look
import io.github.riwayattahtalard.marelle.data.Server
import io.github.riwayattahtalard.marelle.data.Session
import io.github.riwayattahtalard.marelle.data.Vault
import io.github.riwayattahtalard.marelle.data.httpClient
import io.github.riwayattahtalard.marelle.data.meet
import io.github.riwayattahtalard.marelle.data.signIn
import java.net.ServerSocket
import java.nio.file.Files
import java.util.concurrent.TimeUnit
import kotlin.math.absoluteValue
import kotlinx.coroutines.runBlocking
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.rules.ExternalResource

const val PASSWORD = "correct horse"

/** A real server with its own empty folder: it can be switched off, and comes back where it was. */
class TestServer : ExternalResource() {
    private val folder = Files.createTempDirectory("marelle-android-").toFile()
    private val port = ServerSocket(0).use { it.localPort }
    private var process: Process? = null
    val address = "http://127.0.0.1:$port"

    fun start() {
        val started = ProcessBuilder("node", System.getProperty("marelle.server"), folder.path, port.toString())
            .redirectErrorStream(true)
            .start()
        process = started
        val said = StringBuilder()
        val lines = started.inputStream.bufferedReader()
        while (true) {
            val line = lines.readLine() ?: error("the server stopped:\n$said")
            if (line == "ready") break
            said.appendLine(line)
        }
        // Read on, or a server that talks too much would wait
        Thread { runCatching { lines.forEachLine { } } }.apply { isDaemon = true }.start()
    }

    fun stop() {
        process?.run {
            destroyForcibly()
            waitFor(10, TimeUnit.SECONDS)
        }
        process = null
    }

    override fun before() = start()

    override fun after() {
        stop()
        folder.deleteRecursively()
    }

    fun met(): Server = runBlocking { httpClient().meet(address.toHttpUrl()) }

    /** The same account on the player's PC. */
    fun pc(login: String = "alice"): Session = runBlocking { httpClient().let { Session(it, address, it.signIn(address, login, PASSWORD)) } }
}

/** The app without what a test must not touch: Android's Keystore, the home network, the internet. */
class TestMarelle : Marelle(), SingletonImageLoader.Factory {
    /** No Keystore here: this only shows that what is kept isn't the session itself. */
    override val vault = object : Vault {
        override fun close(text: String) = text.reversed()
        override fun open(closed: String) = closed.reversed()
    }
    override fun onCreate() {
        // Robolectric leaves out what starts WorkManager on a phone
        if (!WorkManager.isInitialized()) WorkManagerTestInitHelper.initializeTestWorkManager(this)
        super.onCreate()
    }

    var near = emptyList<Server>()

    override suspend fun nearby() = near
    override suspend fun looksOf(ports: Set<String>) = mapOf("ext_zelda-64" to Look("Zelda 64: Recompiled", "https://pictures.test/zelda")).filterKeys { it in ports }

    /** What Android does when it stopped the app and the player comes back. */
    fun restart() {
        runBlocking { current.value?.second?.close() }
        onCreate()
    }

    override fun newImageLoader(context: PlatformContext) = ImageLoader.Builder(context).components {
        add(
            Interceptor { chain ->
                val hue = chain.request.data.toString().hashCode().absoluteValue % 360
                SuccessResult(ColorImage(Color.HSVToColor(floatArrayOf(hue.toFloat(), 0.45f, 0.55f)), 300, 400), chain.request, DataSource.MEMORY)
            },
        )
    }.build()
}
