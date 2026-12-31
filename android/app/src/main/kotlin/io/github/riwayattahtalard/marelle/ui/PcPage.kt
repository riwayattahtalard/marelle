package io.github.riwayattahtalard.marelle.ui

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Answer
import io.github.riwayattahtalard.marelle.data.Device
import io.github.riwayattahtalard.marelle.data.Doing
import io.github.riwayattahtalard.marelle.data.Download
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Known
import io.github.riwayattahtalard.marelle.data.Library
import io.github.riwayattahtalard.marelle.data.Command
import io.github.riwayattahtalard.marelle.data.Remote
import io.github.riwayattahtalard.marelle.data.Seen
import io.github.riwayattahtalard.marelle.data.pcs
import java.time.Instant
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val LOOK_EVERY_MS = 2_000L

/** What a PC is doing, asked for only while it is on the screen. */
@Composable
fun rememberSeen(remote: Remote, pc: Device?): Seen? {
    var seen by remember(pc?.id) { mutableStateOf<Seen?>(null) }
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(remote, pc?.id, pc?.allowed, owner) {
        if (pc?.allowed != true) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                seen = remote.look(pc.id)
                delay(LOOK_EVERY_MS)
            }
        }
    }
    return seen
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcPage(remote: Remote, library: Library, open: (Game) -> Unit) {
    val devices by remote.devices.collectAsStateWithLifecycle()
    val known by remote.known.collectAsStateWithLifecycle()
    val mine = devices.pcs
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val pc = mine.find { it.id == chosen } ?: mine.firstOrNull()
    val seen = rememberSeen(remote, pc)
    val side = Modifier.padding(horizontal = 16.dp)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical = 8.dp), Arrangement.spacedBy(14.dp)) {
        if (pc == null) {
            Panel(side) { Quiet(stringResource(devices.reason(known))) }
        } else {
            if (mine.size > 1) {
                FlowRow(side, Arrangement.spacedBy(8.dp)) { for (one in mine) Choice(one.name, one.id == pc.id) { chosen = one.id } }
            }
            val online = seen?.online ?: pc.online
            Panel(side) {
                Text(pc.name, style = MaterialTheme.typography.titleLarge)
                Quiet(if (online) stringResource(R.string.pc_on) else stringResource(R.string.pc_off, since(pc)))
            }
            if (online) Now(remote, pc, seen?.state, side)
            val games = remember(pc.games, library) { pc.games.mapNotNull { library[it] }.sortedByDescending { it.lastPlayed ?: Instant.MIN } }
            if (games.isNotEmpty()) {
                Heading(stringResource(R.string.pc_games), side)
                LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(games, { it.key }) { game -> Tile(game, Modifier.width(112.dp)) { open(game) } }
                }
            }
        }
        if (devices.isNotEmpty()) Devices(remote, devices, side)
    }
}

/** Why no PC can be asked. */
private fun List<Device>.reason(known: Known) = when {
    known == Known.OldServer -> R.string.pc_old_server
    none { it.isPc } -> if (known == Known.Yes) R.string.pc_none else if (known == Known.Asking) R.string.connect_searching else R.string.pc_away
    else -> R.string.pc_not_allowed
}

@Composable
private fun since(device: Device) = remember(device.seenAt) { runCatching { ago(Instant.parse(device.seenAt)) }.getOrDefault("") }

@Composable
private fun Now(remote: Remote, pc: Device, doing: Doing?, modifier: Modifier) {
    if (doing == null) return Quiet(stringResource(R.string.pc_listening), modifier)
    for (game in doing.running) {
        Panel(modifier) {
            Text(game.title ?: game.key, style = MaterialTheme.typography.titleMedium)
            Quiet(stringResource(R.string.pc_running, hours(game.minutes * 60)))
            Asked(remote, Command(pc.id, "close", game.key), stringResource(R.string.pc_close), sure = stringResource(R.string.pc_close_sure))
        }
    }
    if (doing.downloads.isNotEmpty()) Heading(stringResource(R.string.pc_downloads), modifier)
    for (download in doing.downloads) DownloadPanel(remote, pc, download, modifier)
    for (install in doing.installs) {
        Panel(modifier) {
            Text(install.name, style = MaterialTheme.typography.titleMedium)
            Quiet(stringResource(R.string.pc_installing))
            Bar(install.progress)
        }
    }
    if (doing.updates.isNotEmpty()) {
        Heading(stringResource(R.string.pc_updates), modifier)
        Panel(modifier) {
            if (doing.updates.count { it.ready } > 1) Asked(remote, Command(pc.id, "update-all"), stringResource(R.string.pc_update_all), first = true)
            for (update in doing.updates) {
                Text(update.name, style = MaterialTheme.typography.titleMedium)
                Quiet(update.line)
                if (update.working) Bar(update.progress)
                else if (update.ready) Asked(remote, Command(pc.id, "update", "port:${update.id}"), stringResource(R.string.pc_update))
                else Quiet(stringResource(R.string.pc_update_there))
            }
        }
    }
    if (doing == Doing()) Quiet(stringResource(R.string.pc_quiet), modifier)
}

@Composable
private fun Bar(progress: Float?) {
    val shape = Modifier.fillMaxWidth().height(6.dp).clearAndSetSemantics {}
    val track = MaterialTheme.colorScheme.surfaceContainerHigh
    if (progress == null) LinearProgressIndicator(shape, trackColor = track) else LinearProgressIndicator({ progress }, shape, trackColor = track)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DownloadPanel(remote: Remote, pc: Device, download: Download, modifier: Modifier) {
    val context = LocalContext.current
    fun order(action: String) = Command(pc.id, action, download.key)
    Panel(modifier) {
        Text(download.title ?: download.key, style = MaterialTheme.typography.titleMedium)
        val state = stringResource(
            when (download.state) {
                "active" -> R.string.download_active
                "extracting" -> R.string.download_extracting
                "queued" -> R.string.download_queued
                "paused" -> R.string.download_paused
                else -> R.string.download_error
            },
        )
        val speed = download.speed?.takeIf { it > 0 }?.let { stringResource(R.string.download_speed, Formatter.formatShortFileSize(context, it)) }
        val left = download.seconds?.takeIf { it > 0 }?.let { stringResource(R.string.download_left, hours(maxOf(it, 60))) }
        Quiet(listOfNotNull(state, stringResource(R.string.percent, (download.progress * 100).toInt()), speed, left).joinToString(" · "))
        Bar(download.progress)
        if (download.state != "extracting") {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (download.state == "active") Asked(remote, order("download-pause"), stringResource(R.string.download_pause))
                else Asked(remote, order("download-resume"), stringResource(R.string.download_resume))
                if (download.state == "queued") Asked(remote, order("download-first"), stringResource(R.string.download_first))
                Asked(remote, order("download-cancel"), stringResource(R.string.cancel), sure = stringResource(R.string.download_cancel_sure))
            }
        }
    }
}

/** A button that asks a PC, and what the PC said. */
@Composable
fun Asked(remote: Remote, order: Command, text: String, modifier: Modifier = Modifier, first: Boolean = false, sure: String? = null, done: ((Answer) -> Unit)? = null) {
    val orders by remote.orders.collectAsStateWithLifecycle()
    val answer = orders[order]
    if (answer?.isOver == true) {
        LaunchedEffect(answer) {
            if (answer.state == "done") {
                remote.forget(order)
                done?.invoke(answer)
            } else {
                delay(SAID_MS)
                remote.forget(order)
            }
        }
    }
    Column(modifier, Arrangement.spacedBy(4.dp)) {
        val going = answer != null && !answer.isOver
        Press(if (going) stringResource(R.string.pc_asking) else text, enabled = !going, first = first, sure = sure) { remote.ask(order) }
        if (answer != null && answer.isOver && answer.state != "done") {
            Text(
                stringResource(answer.words),
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

private const val SAID_MS = 8_000L

val Answer.words
    get() = when (reason) {
        "not-allowed", "device/not-allowed" -> R.string.pc_not_allowed
        "device/away" -> R.string.answer_away
        "not-installed" -> R.string.answer_not_installed
        "running" -> R.string.answer_running
        "busy" -> R.string.answer_busy
        "not-running" -> R.string.answer_not_running
        "not-seen" -> R.string.answer_not_seen
        "still-running" -> R.string.answer_still_running
        "no-sunshine" -> R.string.answer_no_sunshine
        "on-pc" -> R.string.answer_on_pc
        "no-download", "nothing", "not-queued" -> R.string.answer_changed
        "installed" -> R.string.answer_installed
        "not-in-catalog", "not-for-pc", "not-a-port" -> R.string.answer_no_port
        else -> if (state == "expired") R.string.answer_expired else R.string.answer_lost
    }

/** Every device of the account, and the way to sign one out. */
@Composable
private fun Devices(remote: Remote, devices: List<Device>, modifier: Modifier) {
    val scope = rememberCoroutineScope()
    Heading(stringResource(R.string.devices), modifier)
    for (device in devices) {
        Panel(modifier) {
            Text(device.name, style = MaterialTheme.typography.titleMedium)
            val place = when {
                device.mine -> stringResource(R.string.device_mine)
                device.online -> stringResource(R.string.pc_on)
                else -> stringResource(R.string.pc_off, since(device))
            }
            Quiet("$place · ${device.version}")
            if (device.isPc && device.games.isNotEmpty()) Quiet(pluralStringResource(R.plurals.device_games, device.games.size, device.games.size))
            // This phone signs out from its account page, which says what is lost
            if (!device.mine) Press(stringResource(R.string.device_out), sure = stringResource(R.string.device_out_sure)) { scope.launch { remote.remove(device.id) } }
        }
    }
}
