package io.github.riwayattahtalard.marelle.ui

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.Marelle
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Address
import io.github.riwayattahtalard.marelle.data.NotMarelle
import io.github.riwayattahtalard.marelle.data.Refused
import io.github.riwayattahtalard.marelle.data.Server
import io.github.riwayattahtalard.marelle.data.isTooOld
import io.github.riwayattahtalard.marelle.data.meet
import io.github.riwayattahtalard.marelle.data.readAddress
import java.io.IOException
import kotlinx.coroutines.launch

/** Finding the server, then signing in. [known]: the address of a session that ended. */
@Composable
fun ConnectPage(app: Marelle, known: String? = null, done: () -> Unit = {}) {
    var server by remember { mutableStateOf<Server?>(null) }
    var scanning by rememberSaveable { mutableStateOf(false) }
    if (scanning) {
        BackHandler { scanning = false }
        return ScanPage(app, done) { scanning = false }
    }
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally,
    ) {
        Image(painterResource(R.drawable.logo), null, Modifier.size(48.dp, 80.dp))
        val found = server
        Column(Modifier.widthIn(max = 420.dp), Arrangement.spacedBy(14.dp)) {
            if (found == null) ChooseServer(app, known, { scanning = true }) { server = it }
            else {
                BackHandler { server = null }
                SignIn(app, found, { server = null }, done)
            }
        }
    }
}

/** Asked for since Android 17 only; before it, the network is open to every app. */
@SuppressLint("InlinedApi")
private const val HOME_NETWORK = Manifest.permission.ACCESS_LOCAL_NETWORK

@Composable
private fun Title(text: String) = Text(
    text,
    Modifier.fillMaxWidth().semantics { heading() },
    textAlign = TextAlign.Center,
    style = MaterialTheme.typography.headlineMedium,
)

@Composable
private fun Problem(text: String) = Text(
    text,
    Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    color = MaterialTheme.colorScheme.error,
    style = MaterialTheme.typography.bodyMedium,
)

@Composable
private fun ChooseServer(app: Marelle, known: String?, scan: () -> Unit, choose: (Server) -> Unit) {
    val context = LocalContext.current
    var allowed by remember {
        mutableStateOf(Build.VERSION.SDK_INT < 37 || context.checkSelfPermission(HOME_NETWORK) == PackageManager.PERMISSION_GRANTED)
    }
    var search by remember { mutableIntStateOf(0) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        allowed = it
        search++
    }
    var servers by remember { mutableStateOf<List<Server>?>(null) }
    LaunchedEffect(allowed, search) {
        servers = null
        // Refused, nothing would be heard: the typed address still works through Tailscale
        servers = if (allowed) app.nearby() else emptyList()
    }

    var typed by rememberSaveable { mutableStateOf(known?.removePrefix("http://").orEmpty()) }
    var problem by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val words = LocalResources.current
    fun accept(server: Server) {
        if (isTooOld(server.version)) problem = words.getString(R.string.server_old, server.version) else choose(server)
    }
    fun ask() {
        problem = null
        val url = when (val address = readAddress(typed)) {
            is Address.Good -> address.url
            Address.Unreadable -> return run { problem = words.getString(R.string.server_unreadable) }
            Address.Exposed -> return run { problem = words.getString(R.string.server_exposed) }
        }
        asking = true
        scope.launch {
            try {
                accept(app.http.meet(url))
            } catch (_: NotMarelle) {
                problem = words.getString(R.string.server_other)
            } catch (_: IOException) {
                problem = words.getString(R.string.server_away)
            } finally {
                asking = false
            }
        }
    }

    Title(stringResource(R.string.connect_title))
    Quiet(stringResource(R.string.connect_text))
    Press(stringResource(R.string.scan_open), Modifier.fillMaxWidth(), act = scan)
    Heading(stringResource(R.string.connect_nearby))
    val near = servers
    when {
        !allowed -> {
            Quiet(stringResource(R.string.connect_permission))
            Button({ permission.launch(HOME_NETWORK) }) { Text(stringResource(R.string.connect_search)) }
        }
        near == null -> Quiet(stringResource(R.string.connect_searching))
        near.isEmpty() -> {
            Quiet(stringResource(R.string.connect_none))
            TextButton({ search++ }) { Text(stringResource(R.string.retry)) }
        }
        else -> for (server in near) {
            Panel(Modifier.clickable { problem = null; accept(server) }) {
                Text(server.host.ifEmpty { "Marelle" }, style = MaterialTheme.typography.titleMedium)
                Quiet(server.address.removePrefix("http://"))
            }
        }
    }
    OutlinedTextField(
        typed,
        { typed = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.connect_address)) },
        supportingText = { Text(stringResource(R.string.connect_address_hint)) },
        singleLine = true,
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions { if (typed.isNotBlank()) ask() },
    )
    problem?.let { Problem(it) }
    Button(::ask, Modifier.fillMaxWidth().heightIn(min = 52.dp), typed.isNotBlank() && !asking, MaterialTheme.shapes.small) {
        Text(stringResource(if (asking) R.string.connect_searching else R.string.connect_continue))
    }
}

@Composable
private fun ColumnScope.SignIn(app: Marelle, server: Server, other: () -> Unit, done: () -> Unit) {
    var login by rememberSaveable { mutableStateOf("") }
    // Not kept when the phone puts the app aside: it would be written down
    val password = remember { TextFieldState() }
    var problem by remember { mutableStateOf<Int?>(null) }
    var asking by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    fun ask() {
        problem = null
        asking = true
        scope.launch {
            try {
                app.signIn(server, login, password.text.toString())
                done()
            } catch (error: Refused) {
                problem = when (error.status) {
                    401 -> R.string.sign_in_wrong
                    429 -> R.string.sign_in_slow_down
                    else -> R.string.sign_in_failed
                }
            } catch (_: IOException) {
                problem = R.string.server_away
            } finally {
                asking = false
            }
        }
    }
    val ready = login.isNotBlank() && password.text.isNotEmpty() && !asking

    Title(stringResource(R.string.sign_in))
    Quiet(server.host.ifEmpty { server.address.removePrefix("http://") }, Modifier.align(Alignment.CenterHorizontally))
    OutlinedTextField(
        login,
        { login = it },
        Modifier.fillMaxWidth().semantics { contentType = ContentType.Username },
        label = { Text(stringResource(R.string.sign_in_login)) },
        singleLine = true,
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
    )
    OutlinedSecureTextField(
        password,
        Modifier.fillMaxWidth().semantics { contentType = ContentType.Password },
        label = { Text(stringResource(R.string.sign_in_password)) },
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
        onKeyboardAction = { if (ready) ask() },
    )
    problem?.let { Problem(stringResource(it)) }
    Button(::ask, Modifier.fillMaxWidth().heightIn(min = 52.dp), ready, MaterialTheme.shapes.small) { Text(stringResource(R.string.sign_in)) }
    TextButton(other, Modifier.align(Alignment.CenterHorizontally)) { Text(stringResource(R.string.sign_in_other_server)) }
}
