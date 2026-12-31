package io.github.riwayattahtalard.marelle.ui

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Field
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Kind
import io.github.riwayattahtalard.marelle.data.PlayStatus
import io.github.riwayattahtalard.marelle.data.Repository
import io.github.riwayattahtalard.marelle.data.Save
import java.time.Instant
import kotlinx.coroutines.delay

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun GamePage(repository: Repository, game: Game, note: String, back: () -> Unit) {
    fun change(field: Field, value: Any) = repository.change(game, field, value.toString())
    Column(Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).navigationBarsPadding()) {
        Box(Modifier.fillMaxWidth().height(260.dp)) {
            Art(game.hero, "", Modifier.fillMaxSize(), RectangleShape)
            // The clock and the arrow are read over any picture
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to SHADE, 0.35f to Color.Transparent, 0.45f to Color.Transparent, 1f to MaterialTheme.colorScheme.background)))
            Row(Modifier.fillMaxWidth().statusBarsPadding(), Arrangement.SpaceBetween) {
                Sign(R.drawable.ic_back, stringResource(R.string.back), click = back)
                Row {
                    Switch(R.drawable.ic_pin, R.drawable.ic_pin, R.string.game_pin, game.isPinned) { change(Field.Pinned, it) }
                    Switch(R.drawable.ic_star, R.drawable.ic_star_outline, R.string.game_favorite, game.isFavorite) { change(Field.Favorite, it) }
                }
            }
            Column(Modifier.align(Alignment.BottomStart).padding(horizontal = 16.dp)) {
                val place = game.platform ?: if (game.kind == Kind.Port) stringResource(game.kind.label) else shopName(game.shop)
                Text(place, color = accentOf(game.kind), style = MaterialTheme.typography.labelLarge)
                Text(game.title, Modifier.semantics { heading() }, maxLines = 3, style = MaterialTheme.typography.headlineMedium)
            }
        }
        Column(Modifier.widthIn(max = 720.dp).padding(16.dp), Arrangement.spacedBy(14.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Figure(hours(game.playTimeInSeconds), stringResource(R.string.game_played), Modifier.weight(1f))
                Figure(game.lastPlayed?.let(::ago) ?: stringResource(R.string.game_never), stringResource(R.string.game_last), Modifier.weight(1f))
            }
            if (game.achievementCount > 0) {
                Panel {
                    Line(stringResource(R.string.game_achievements), stringResource(R.string.game_achievements_of, game.unlockedAchievementCount, game.achievementCount))
                    LinearProgressIndicator(
                        { game.unlockedAchievementCount.toFloat() / game.achievementCount },
                        // The line above says it already
                        Modifier.fillMaxWidth().height(6.dp).clearAndSetSemantics {},
                        trackColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                    )
                }
            }
            OnPc(repository.remote, game)
            Heading(stringResource(R.string.game_status))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (status in PlayStatus.entries) {
                    val chosen = game.status == status
                    Choice(stringResource(status.label), chosen, alone = true) { change(Field.Status, if (chosen) PlayStatus.NONE else status.word) }
                }
            }
            Heading(stringResource(R.string.game_note))
            NoteField(game.key, note) { change(Field.Note, it) }
            Heading(stringResource(R.string.game_saves))
            Saves(repository, game)
        }
    }
}

private val SHADE = Color(0xB3140C18)

@Composable
private fun Switch(on: Int, off: Int, name: Int, chosen: Boolean, choose: (Boolean) -> Unit) {
    IconToggleButton(chosen, choose) {
        Icon(
            painterResource(if (chosen) on else off),
            stringResource(name),
            tint = if (chosen) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onBackground,
        )
    }
}

/** Saved by itself: a moment after the last letter, and on the way out. */
@Composable
private fun NoteField(key: String, kept: String, save: (String) -> Unit) {
    var text by rememberSaveable(key) { mutableStateOf(kept) }
    // What this field last read or saved. Anything else in the library comes from another device
    var known by rememberSaveable(key) { mutableStateOf(kept) }
    val hint = stringResource(R.string.game_note_hint)
    val saveNow by rememberUpdatedState {
        if (text != known) {
            known = text
            save(text)
        }
    }
    LaunchedEffect(kept) {
        if (kept != known && text == known) text = kept
        if (text == kept) known = kept
    }
    LaunchedEffect(text) {
        delay(SAVE_AFTER_MS)
        saveNow()
    }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { saveNow() }
    DisposableEffect(key) { onDispose { saveNow() } }
    OutlinedTextField(
        text,
        { text = it.take(LONGEST_NOTE) },
        Modifier.fillMaxWidth().heightIn(min = 140.dp).semantics { contentDescription = hint },
        placeholder = { Text(hint) },
        shape = MaterialTheme.shapes.medium,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
    )
}

private const val SAVE_AFTER_MS = 900L

/** The server refuses longer ones. */
private const val LONGEST_NOTE = 20_000

private sealed interface Seen {
    data object Asking : Seen
    data object Unknown : Seen
    data class Known(val saves: List<Save>) : Seen
}

@Composable
private fun Saves(repository: Repository, game: Game) {
    val context = LocalContext.current
    val seen by produceState<Seen>(Seen.Asking, repository, game.key) {
        repository.saves(game).collect { value = if (it == null) Seen.Unknown else Seen.Known(it) }
    }
    when (val now = seen) {
        Seen.Asking -> Quiet(stringResource(R.string.connect_searching))
        Seen.Unknown -> Quiet(stringResource(R.string.game_saves_away))
        is Seen.Known -> if (now.saves.isEmpty()) Quiet(stringResource(R.string.game_no_saves)) else {
            Panel {
                for (save in now.saves) {
                    val at = remember(save) { runCatching { ago(Instant.parse(save.at)) }.getOrDefault("") }
                    Line(save.name ?: stringResource(R.string.game_save_files), "$at · ${Formatter.formatShortFileSize(context, save.bytes)}")
                }
            }
        }
    }
}
