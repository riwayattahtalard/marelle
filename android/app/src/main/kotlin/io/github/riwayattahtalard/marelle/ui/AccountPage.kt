package io.github.riwayattahtalard.marelle.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.Account
import io.github.riwayattahtalard.marelle.BuildConfig
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Me
import io.github.riwayattahtalard.marelle.data.Repository
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun AccountPage(account: Account, repository: Repository, me: Me?, waiting: Int, read: Any, signOut: () -> Unit, back: () -> Unit) {
    var asking by rememberSaveable { mutableStateOf(false) }
    val synced by produceState<Instant?>(null, read) { value = withContext(Dispatchers.IO) { repository.lastSync() } }
    Column(Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).navigationBarsPadding(), Arrangement.spacedBy(12.dp)) {
        PageTop(stringResource(R.string.account), back)
        Column(Modifier.widthIn(max = 720.dp).padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp)) {
            Panel {
                Text(me?.displayName.orEmpty().ifEmpty { me?.username.orEmpty() }, style = MaterialTheme.typography.titleLarge)
                Line(stringResource(R.string.account_server), account.address.substringAfter("://"))
                Line(stringResource(R.string.account_version), account.version)
                // Always a line: read a moment later, it would push the button away from the finger
                Line(stringResource(R.string.account_synced), synced?.let { ago(it) } ?: "–")
                Line(stringResource(R.string.account_app), BuildConfig.VERSION_NAME)
                if (waiting > 0) Text(pluralStringResource(R.plurals.account_waiting, waiting, waiting), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
            }
            OutlinedButton({ asking = true }, Modifier.fillMaxWidth().heightIn(min = 52.dp), shape = MaterialTheme.shapes.small) {
                Text(stringResource(R.string.sign_out))
            }
        }
    }
    if (asking) {
        AlertDialog(
            { asking = false },
            { TextButton(signOut) { Text(stringResource(R.string.sign_out), color = MaterialTheme.colorScheme.error) } },
            dismissButton = { TextButton({ asking = false }) { Text(stringResource(R.string.cancel)) } },
            title = { Text(stringResource(R.string.sign_out)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.sign_out_text))
                    if (waiting > 0) Text(pluralStringResource(R.plurals.sign_out_lost, waiting, waiting), color = MaterialTheme.colorScheme.error)
                }
            },
        )
    }
}
