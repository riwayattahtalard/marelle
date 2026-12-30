package io.github.riwayattahtalard.marelle.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Bilan
import io.github.riwayattahtalard.marelle.data.Library
import io.github.riwayattahtalard.marelle.data.Played
import io.github.riwayattahtalard.marelle.data.Repository
import io.github.riwayattahtalard.marelle.data.keyOf
import java.time.YearMonth
import java.time.ZoneOffset

@Composable
fun BilanPage(repository: Repository, library: Library, back: () -> Unit) {
    val now = remember { YearMonth.now(ZoneOffset.UTC) }
    var year by rememberSaveable { mutableIntStateOf(now.year) }
    // 0: the whole year, as the server counts
    var month by rememberSaveable { mutableIntStateOf(now.monthValue) }
    fun move(by: Long) {
        if (month == 0) year += by.toInt()
        else YearMonth.of(year, month).plusMonths(by).let { year = it.year; month = it.monthValue }
    }
    val asked = year to month
    val seen by produceState<Pair<Pair<Int, Int>, Bilan?>?>(null, repository, asked) {
        repository.bilan(year, month).collect { value = asked to it }
    }
    Column(
        Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).navigationBarsPadding(),
        Arrangement.spacedBy(12.dp),
    ) {
        PageTop(stringResource(R.string.bilan), back)
        Column(Modifier.widthIn(max = 720.dp).padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Choice(stringResource(R.string.bilan_month), month != 0) { if (month == 0) month = if (year == now.year) now.monthValue else 12 }
                Choice(stringResource(R.string.bilan_year), month == 0) { month = 0 }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Sign(R.drawable.ic_previous, stringResource(R.string.bilan_before), enabled = year > 2000) { move(-1) }
                Text(
                    if (month == 0) year.toString() else monthName(YearMonth.of(year, month)),
                    Modifier.weight(1f),
                    textAlign = TextAlign.Center,
                    style = MaterialTheme.typography.titleLarge,
                )
                val latest = if (month == 0) year >= now.year else YearMonth.of(year, month) >= now
                Sign(R.drawable.ic_next, stringResource(R.string.bilan_after), enabled = !latest) { move(1) }
            }
            // Not the figures of the period before, while the next one is on its way
            val answer = seen?.takeIf { it.first == asked }
            val bilan = answer?.second
            when {
                answer == null -> Quiet(stringResource(R.string.connect_searching))
                bilan == null -> Quiet(stringResource(R.string.bilan_away))
                bilan.seconds == 0L -> Quiet(stringResource(R.string.bilan_nothing))
                else -> Figures(bilan, library)
            }
        }
    }
}

@Composable
private fun Figures(bilan: Bilan, library: Library) {
    val figures = listOf(
        hours(bilan.seconds) to R.string.bilan_played,
        bilan.days.toString() to R.string.bilan_days,
        bilan.games.toString() to R.string.bilan_games,
        bilan.streak.toString() to R.string.bilan_streak,
        bilan.sessions.toString() to R.string.bilan_sessions,
        bilan.achievements.toString() to R.string.bilan_achievements,
    )
    for (pair in figures.chunked(2)) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            for ((value, words) in pair) Figure(value, stringResource(words), Modifier.weight(1f))
        }
    }
    Panel { Bars(bilan.bars, Modifier.fillMaxWidth().height(140.dp)) }
    Heading(stringResource(R.string.bilan_top))
    for (game in bilan.top) PlayedRow(game, library, hours(game.seconds))
    if (bilan.finished.isNotEmpty()) {
        Heading(stringResource(R.string.bilan_finished))
        for (game in bilan.finished) PlayedRow(game, library, null)
    }
}

/** The library knows the names of the ports, the server doesn't. */
@Composable
private fun PlayedRow(played: Played, library: Library, time: String?) {
    val game = library[keyOf(played.shop, played.objectId)]
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Art(game?.cover ?: played.coverImageUrl, "", Modifier.size(42.dp, 56.dp))
        Text(game?.title ?: played.title, Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLarge)
        if (time != null) Text(time, style = MaterialTheme.typography.bodyMedium)
    }
}

/** A bar a day, or a month. The figures beside it say the same to a screen reader. */
@Composable
fun Bars(values: List<Long>, modifier: Modifier) {
    val full = MaterialTheme.colorScheme.primary
    val empty = MaterialTheme.colorScheme.surfaceContainerHigh
    Canvas(modifier) {
        if (values.isEmpty()) return@Canvas
        val most = values.max().coerceAtLeast(1)
        val step = size.width / values.size
        val wide = step * 0.72f
        for ((index, value) in values.withIndex()) {
            val high = if (value == 0L) 3.dp.toPx() else (size.height * value / most).coerceAtLeast(5.dp.toPx())
            drawRoundRect(
                if (value == 0L) empty else full,
                Offset(index * step + (step - wide) / 2, size.height - high),
                Size(wide, high),
                CornerRadius(minOf(wide / 3, 4.dp.toPx())),
            )
        }
    }
}
