package io.github.riwayattahtalard.marelle

import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import io.github.riwayattahtalard.marelle.design.Dome

enum class Tab(@param:StringRes val label: Int, @param:DrawableRes val icon: Int, @param:StringRes val empty: Int) {
    Home(R.string.tab_home, R.drawable.tab_home, R.string.empty_home),
    Library(R.string.tab_library, R.drawable.tab_library, R.string.empty_library),
    Catalogue(R.string.tab_catalogue, R.drawable.tab_catalogue, R.string.empty_catalogue),
    Friends(R.string.tab_friends, R.drawable.tab_friends, R.string.empty_friends),
    Pc(R.string.tab_pc, R.drawable.tab_pc, R.string.empty_pc),
}

private const val LARGEST_LABEL = 1.15f

/** The app's frame: a page and the five tabs under it. */
@Composable
fun Shell(first: Tab = Tab.Home) {
    var tab by rememberSaveable { mutableStateOf(first) }
    // Back goes home before it leaves
    BackHandler(enabled = tab != Tab.Home) { tab = Tab.Home }
    Scaffold(bottomBar = { TabBar(tab) { tab = it } }) { inside ->
        Empty(tab, Modifier.padding(inside))
    }
}

@Composable
private fun TabBar(current: Tab, choose: (Tab) -> Unit) {
    Row(
        Modifier
            .background(MaterialTheme.colorScheme.surfaceContainer)
            .navigationBarsPadding()
            .fillMaxWidth()
            .selectableGroup(),
    ) {
        for (tab in Tab.entries) {
            val active = tab == current
            Column(
                Modifier
                    .weight(1f)
                    .selectable(active, role = Role.Tab) { choose(tab) }
                    .heightIn(min = 64.dp)
                    .padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                val colors = MaterialTheme.colorScheme
                Box(
                    Modifier
                        .size(width = 48.dp, height = 32.dp)
                        .clip(Dome)
                        .background(if (active) colors.primary else Color.Transparent),
                    Alignment.Center,
                ) {
                    Icon(painterResource(tab.icon), null, Modifier.size(20.dp), if (active) colors.onPrimary else colors.onSurfaceVariant)
                }
                // Five words share the width: past this size they would be cut
                val density = LocalDensity.current
                CompositionLocalProvider(LocalDensity provides Density(density.density, minOf(density.fontScale, LARGEST_LABEL))) {
                    Text(
                        stringResource(tab.label),
                        color = if (active) colors.onSurface else colors.onSurfaceVariant,
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

/** A page with nothing in it yet. */
@Composable
private fun Empty(tab: Tab, modifier: Modifier) {
    Column(
        modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        Image(painterResource(R.drawable.logo), null, Modifier.size(width = 58.dp, height = 96.dp))
        Text(stringResource(tab.label), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
        Text(
            stringResource(tab.empty),
            Modifier.widthIn(max = 320.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyLarge.copy(lineBreak = LineBreak.Heading),
        )
    }
}
