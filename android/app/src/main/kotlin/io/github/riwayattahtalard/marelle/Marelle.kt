package io.github.riwayattahtalard.marelle

import android.app.Application
import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.core.content.edit
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import io.github.riwayattahtalard.marelle.data.Look
import io.github.riwayattahtalard.marelle.data.Me
import io.github.riwayattahtalard.marelle.data.PhoneVault
import io.github.riwayattahtalard.marelle.data.Reach
import io.github.riwayattahtalard.marelle.data.Remote
import io.github.riwayattahtalard.marelle.data.Repository
import io.github.riwayattahtalard.marelle.data.Server
import io.github.riwayattahtalard.marelle.data.Session
import io.github.riwayattahtalard.marelle.data.Store
import io.github.riwayattahtalard.marelle.data.Tokens
import io.github.riwayattahtalard.marelle.data.Vault
import io.github.riwayattahtalard.marelle.data.claim
import io.github.riwayattahtalard.marelle.data.httpClient
import io.github.riwayattahtalard.marelle.data.json
import io.github.riwayattahtalard.marelle.data.nearby
import io.github.riwayattahtalard.marelle.data.portLooks
import io.github.riwayattahtalard.marelle.data.read
import io.github.riwayattahtalard.marelle.data.signIn
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable

/** Who is signed in, and where. */
@Serializable
data class Account(val address: String, val server: String, val version: String, val user: String) {
    /** One file per account of a server: two libraries never mix. */
    val file get() = "library-$server-$user.db"
}

open class Marelle : Application() {
    protected open val vault: Vault by lazy { PhoneVault() }
    val http by lazy { httpClient() }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val kept by lazy { getSharedPreferences("account", Context.MODE_PRIVATE) }

    private val open = MutableStateFlow<Pair<Account, Repository>?>(null)

    /** The account in use and its library; null when nobody is signed in. */
    val current: StateFlow<Pair<Account, Repository>?> = open

    override fun onCreate() {
        super.onCreate()
        val account = kept.getString("account", null)?.let { json.decodeFromString<Account>(it) } ?: return
        // A session this phone can't open any more: the library stays readable, and the password is asked for
        val tokens = kept.getString("session", null)?.let(vault::open)?.let { json.decodeFromString<Tokens>(it) } ?: Tokens("", "")
        use(account, tokens)
    }

    open suspend fun nearby(): List<Server> = http.nearby()
    protected open suspend fun looksOf(ports: Set<String>): Map<String, Look> = http.portLooks(ports)

    /** The name the player gave it, or its model. */
    private val phone by lazy {
        val name = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.trim().orEmpty().ifEmpty { Build.MODEL.orEmpty() }
        Remote.Phone(name.ifEmpty { "Android" }.take(60), BuildConfig.VERSION_NAME)
    }

    private fun use(account: Account, tokens: Tokens) {
        open.value = account to Repository(Session(http, account.address, tokens), Store(this, account.file), ::looksOf, scope, ::sendLater, phone)
    }

    suspend fun signIn(server: Server, login: String, password: String) {
        enter(server, http.signIn(server.address, login, password))
    }

    /** With the code a PC shows. */
    suspend fun pair(server: Server, code: String) = enter(server, http.claim(server.address, code, phone.name, phone.version))

    private suspend fun enter(server: Server, tokens: Tokens) {
        val me = read<Me>(Session(http, server.address, tokens).call("profile", "me"))
        val account = Account(server.address, server.id, server.version, me.id)
        val closed = withContext(Dispatchers.IO) { vault.close(json.encodeToString(tokens)) }
        kept.edit {
            putString("account", json.encodeToString(account))
            putString("session", closed)
        }
        // Two of them never write to the same file
        open.value?.second?.close()
        use(account, tokens)
    }

    /** Leaves nothing of the account on this phone. */
    fun signOut() {
        val (_, repository) = open.value ?: return
        open.value = null
        kept.edit { clear() }
        WorkManager.getInstance(this).cancelUniqueWork(SEND)
        scope.launch(Dispatchers.IO) {
            repository.close()
            // That of an account whose session ended before this one, too
            databaseList().filter { it.startsWith("library-") }.forEach(::deleteDatabase)
            // The server forgets the session too, if it can be reached
            runCatching { repository.end() }
            ResumeWidget.refresh(this@Marelle)
        }
    }

    private fun sendLater() {
        val work = OneTimeWorkRequestBuilder<SendWorker>()
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 1, TimeUnit.MINUTES)
            .build()
        WorkManager.getInstance(this).enqueueUniqueWork(SEND, ExistingWorkPolicy.KEEP, work)
    }

    private companion object {
        const val SEND = "send"
    }
}

/** Sends what was changed without the server, once there is a network again. */
class SendWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val (_, repository) = (applicationContext as Marelle).current.value ?: return Result.success()
        // Signed out: only the player can go on
        val done = repository.sync(pull = false) || repository.reach.value == Reach.SignedOut
        return if (done) Result.success() else Result.retry()
    }
}
