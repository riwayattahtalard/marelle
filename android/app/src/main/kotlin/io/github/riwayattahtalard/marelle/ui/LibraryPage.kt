package io.github.riwayattahtalard.marelle.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Filter
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Kind
import io.github.riwayattahtalard.marelle.data.Library
import io.github.riwayattahtalard.marelle.data.Order
import io.github.riwayattahtalard.marelle.data.PlayStatus
import io.github.riwayattahtalard.marelle.data.through

@Composable
fun LibraryPage(library: Library, open: (Game) -> Unit) {
    var words by rememberSaveable { mutableStateOf("") }
    var kind by rememberSaveable { mutableStateOf<Kind?>(null) }
    var shop by rememberSaveable { mutableStateOf<String?>(null) }
    var status by rememberSaveable { mutableStateOf<PlayStatus?>(null) }
    var favorites by rememberSaveable { mutableStateOf(false) }
    var order by rememberSaveable { mutableStateOf(Order.Played) }
    var listed by rememberSaveable { mutableStateOf(false) }
    val games = remember(library, words, kind, shop, status, favorites, order) {
        library.games.through(Filter(words, kind, shop, status, favorites, order))
    }
    // Another choice starts from the top; coming back from a game doesn't
    val grid = rememberLazyGridState()
    val asked = listOf(words, kind, shop, status, favorites, order).toString()
    var shown by rememberSaveable { mutableStateOf(asked) }
    LaunchedEffect(asked) {
        if (asked != shown) {
            shown = asked
            grid.scrollToItem(0)
        }
    }
    val shops = remember(library) { library.games.filter { it.kind == Kind.Pc }.map { it.shop }.distinct().sorted() }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                words,
                { words = it },
                Modifier.weight(1f),
                placeholder = { Text(stringResource(R.string.library_search), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                trailingIcon = if (words.isEmpty()) null else ({ Sign(R.drawable.ic_close, stringResource(R.string.library_clear)) { words = "" } }),
                singleLine = true,
                shape = MaterialTheme.shapes.small,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            )
            Sorting(order) { order = it }
            if (listed) Sign(R.drawable.tab_library, stringResource(R.string.library_as_grid)) { listed = false }
            else Sign(R.drawable.ic_list, stringResource(R.string.library_as_list)) { listed = true }
        }
        LazyVerticalGrid(
            if (listed) GridCells.Adaptive(320.dp) else GridCells.Adaptive(104.dp),
            Modifier.fillMaxSize(),
            grid,
            contentPadding = PaddingValues(16.dp, 8.dp, 16.dp, 24.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(if (listed) 4.dp else 16.dp),
        ) {
            // They leave with the games: lying down, the screen is small
            item("filters", { GridItemSpan(maxLineSpan) }) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Choices {
                        Choice(stringResource(R.string.kind_all), kind == null) { kind = null; shop = null }
                        for (one in Kind.entries) Choice(stringResource(one.label), kind == one, accent = accentOf(one)) { kind = one; shop = null }
                    }
                    if (kind == Kind.Pc && shops.size > 1) {
                        Choices { for (one in shops) Choice(shopName(one), shop == one, alone = true) { shop = if (shop == one) null else one } }
                    }
                    Choices {
                        Choice(stringResource(R.string.favorites), favorites, alone = true) { favorites = !favorites }
                        for (one in PlayStatus.entries) Choice(stringResource(one.label), status == one, alone = true) { status = if (status == one) null else one }
                    }
                }
            }
            if (games.isEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Quiet(stringResource(if (library.games.isEmpty()) R.string.library_empty else R.string.library_none))
                }
            }
            items(games, { it.key }) { game -> if (listed) RowOf(game) { open(game) } else Tile(game) { open(game) } }
        }
    }
}

/** Emulation is peach and the ports lilac, as on the PC. */
@Composable
fun accentOf(kind: Kind): Color = when (kind) {
    Kind.Pc -> MaterialTheme.colorScheme.primary
    Kind.Emulation -> MaterialTheme.colorScheme.secondary
    Kind.Port -> MaterialTheme.colorScheme.tertiary
}

@Composable
private fun Choices(content: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) { content() }
}

@Composable
private fun Sorting(order: Order, choose: (Order) -> Unit) {
    var opened by remember { mutableStateOf(false) }
    Box {
        Sign(R.drawable.ic_sort, stringResource(R.string.library_sort)) { opened = true }
        DropdownMenu(opened, { opened = false }, containerColor = MaterialTheme.colorScheme.surfaceContainerHigh) {
            for (one in Order.entries) {
                DropdownMenuItem(
                    { Text(stringResource(one.label), color = if (one == order) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface) },
                    { choose(one); opened = false },
                    Modifier.semantics { selected = one == order },
                )
            }
        }
    }
}

@Composable
private fun RowOf(game: Game, open: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).clickable(role = Role.Button, onClick = open).padding(vertical = 4.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Art(game.cover, "", Modifier.size(48.dp, 64.dp))
        Column(Modifier.weight(1f)) {
            Text(game.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLarge)
            val words = facts(game).ifEmpty { stringResource(R.string.game_never) }
            Text(words, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
        }
        game.status?.let { Text(stringResource(it.label), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium) }
    }
}
