package io.github.riwayattahtalard.marelle.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Bilan
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Library
import io.github.riwayattahtalard.marelle.data.Repository
import java.time.YearMonth
import java.time.ZoneOffset

private const val RECENT = 12

/** [read] changes each time the server was read: the month is asked for again. */
@Composable
fun HomePage(repository: Repository, library: Library, read: Any, open: (Game) -> Unit, openBilan: () -> Unit) {
    val played = remember(library) { library.games.filter { it.lastPlayed != null }.sortedByDescending { it.lastPlayed }.take(RECENT + 1) }
    // The server cuts its days at midnight UTC
    val month = remember(read) { YearMonth.now(ZoneOffset.UTC) }
    val bilan by produceState<Bilan?>(null, repository, month, read) { repository.bilan(month.year, month.monthValue).collect { if (it != null) value = it } }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical = 8.dp),
        Arrangement.spacedBy(16.dp),
    ) {
        val side = Modifier.padding(horizontal = 16.dp)
        val last = played.firstOrNull()
        if (last == null) Quiet(stringResource(R.string.empty_home), side) else Resume(last, side) { open(last) }
        if (played.size > 1) {
            Heading(stringResource(R.string.home_recent), side)
            LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(played.drop(1), { it.key }) { game -> Tile(game, Modifier.width(112.dp)) { open(game) } }
            }
        }
        Heading(stringResource(R.string.home_month), side)
        Panel(side.clip(MaterialTheme.shapes.large).clickable(role = Role.Button, onClick = openBilan)) {
            val seen = bilan
            if (seen == null || seen.seconds == 0L) Quiet(stringResource(R.string.home_nothing_month))
            else {
                Text(hours(seen.seconds), style = MaterialTheme.typography.headlineMedium)
                Bars(seen.bars, Modifier.fillMaxWidth().heightIn(min = 56.dp, max = 56.dp))
                Quiet("${stringResource(R.string.bilan_games)} : ${seen.games}")
                Quiet("${stringResource(R.string.bilan_days)} : ${seen.days}")
            }
        }
    }
}

/** The last game played, in wide. */
@Composable
private fun Resume(game: Game, modifier: Modifier, open: () -> Unit) {
    Box(
        modifier
            .fillMaxWidth()
            .heightIn(min = 220.dp)
            .clip(MaterialTheme.shapes.large)
            .clickable(role = Role.Button, onClick = open),
    ) {
        Art(game.hero, "", Modifier.matchParentSize())
        Column(
            Modifier
                .align(Alignment.BottomStart)
                .fillMaxWidth()
                .background(Brush.verticalGradient(listOf(Color.Transparent, MaterialTheme.colorScheme.background.copy(alpha = 0.94f))))
                .padding(start = 16.dp, end = 16.dp, top = 36.dp, bottom = 14.dp),
        ) {
            Text(stringResource(R.string.home_resume), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
            Text(game.title, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.headlineSmall)
            Text(facts(game), style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** "4,5 h · yesterday" */
@Composable
fun facts(game: Game): String =
    listOfNotNull(hours(game.playTimeInSeconds).takeIf { game.playTimeInSeconds > 0 }, game.lastPlayed?.let(::ago)).joinToString(" · ")

/** A game in a grid or a row: its cover, its name, how long it was played. */
@Composable
fun Tile(game: Game, modifier: Modifier = Modifier, open: () -> Unit) {
    Column(modifier.clip(MaterialTheme.shapes.medium).clickable(role = Role.Button, onClick = open), Arrangement.spacedBy(2.dp)) {
        Art(game.cover, game.title, Modifier.fillMaxWidth().aspectRatio(3f / 4f))
        Text(game.title, Modifier.padding(top = 5.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLarge)
        Text(
            if (game.playTimeInSeconds > 0) hours(game.playTimeInSeconds) else stringResource(R.string.game_never),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
