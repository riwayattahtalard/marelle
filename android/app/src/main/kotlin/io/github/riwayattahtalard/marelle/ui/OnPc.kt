package io.github.riwayattahtalard.marelle.ui

import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Kind
import io.github.riwayattahtalard.marelle.data.Command
import io.github.riwayattahtalard.marelle.data.Remote
import io.github.riwayattahtalard.marelle.data.pcs

private const val MOONLIGHT = "com.limelight"

/** Moonlight opens on the PC's game: it finds both by their exact names (its `ShortcutTrampoline`). */
internal fun moonlight(pc: String, game: String): Intent = Intent()
    .setComponent(ComponentName(MOONLIGHT, "$MOONLIGHT.ShortcutTrampoline"))
    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    .putExtra("Name", pc)
    .putExtra("AppName", game)

private fun Context.open(intent: Intent) = try {
    startActivity(intent)
    true
} catch (_: ActivityNotFoundException) {
    false
}

/** What this game's page can ask of the PCs. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OnPc(remote: Remote, game: Game) {
    val devices by remote.devices.collectAsStateWithLifecycle()
    val pcs = devices.pcs
    val context = LocalContext.current
    var noMoonlight by remember { mutableStateOf(false) }
    val having = pcs.filter { game.key in it.games }
    // A port can go on any PC that is on; the rest is installed there
    val without = if (game.kind == Kind.Port) pcs.filter { it.online && game.key !in it.games } else emptyList()
    if (having.isEmpty() && without.isEmpty()) return
    Heading(stringResource(R.string.pc_yours))
    for (pc in having) {
        Panel {
            Text(pc.name, style = MaterialTheme.typography.titleMedium)
            if (!pc.online) Quiet(stringResource(R.string.answer_away)) else {
                val seen = rememberSeen(remote, pc)
                val running = seen?.state?.running?.any { it.key == game.key } == true
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (running) Asked(remote, Command(pc.id, "close", game.key), stringResource(R.string.pc_close), sure = stringResource(R.string.pc_close_sure))
                    else Asked(remote, Command(pc.id, "launch", game.key), stringResource(R.string.pc_launch), first = true)
                    Asked(remote, Command(pc.id, "stream", game.key), stringResource(R.string.pc_stream)) { answer ->
                        noMoonlight = !context.open(moonlight(pc.name, answer.reason ?: game.title))
                    }
                }
                if (noMoonlight) {
                    Quiet(stringResource(R.string.moonlight_missing))
                    Press(stringResource(R.string.moonlight_get)) { context.open(Intent(Intent.ACTION_VIEW, "https://moonlight-stream.org".toUri())) }
                }
            }
        }
    }
    for (pc in without) {
        Panel {
            Text(pc.name, style = MaterialTheme.typography.titleMedium)
            Quiet(stringResource(R.string.pc_install_text))
            Asked(remote, Command(pc.id, "install", game.key), stringResource(R.string.pc_install))
        }
    }
}
