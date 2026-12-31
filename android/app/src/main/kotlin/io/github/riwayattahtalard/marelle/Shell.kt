package io.github.riwayattahtalard.marelle

import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.riwayattahtalard.marelle.data.Me
import io.github.riwayattahtalard.marelle.data.Reach
import io.github.riwayattahtalard.marelle.data.Repository
import io.github.riwayattahtalard.marelle.design.Dome
import io.github.riwayattahtalard.marelle.ui.AccountPage
import io.github.riwayattahtalard.marelle.ui.Art
import io.github.riwayattahtalard.marelle.ui.BilanPage
import io.github.riwayattahtalard.marelle.ui.ConnectPage
import io.github.riwayattahtalard.marelle.ui.GamePage
import io.github.riwayattahtalard.marelle.ui.HomePage
import io.github.riwayattahtalard.marelle.ui.LibraryPage
import io.github.riwayattahtalard.marelle.ui.PageTop
import io.github.riwayattahtalard.marelle.ui.PcPage
import io.github.riwayattahtalard.marelle.ui.Quiet
import io.github.riwayattahtalard.marelle.ui.Strip
import io.github.riwayattahtalard.marelle.ui.rememberNews
import kotlinx.coroutines.launch

enum class Tab(@param:StringRes val label: Int, @param:DrawableRes val icon: Int, @param:StringRes val empty: Int = 0) {
    Home(R.string.tab_home, R.drawable.tab_home),
    Library(R.string.tab_library, R.drawable.tab_library),
    Catalogue(R.string.tab_catalogue, R.drawable.tab_catalogue, R.string.empty_catalogue),
    Friends(R.string.tab_friends, R.drawable.tab_friends, R.string.empty_friends),
    Pc(R.string.tab_pc, R.drawable.tab_pc),
}

private const val LARGEST_LABEL = 1.15f

/** What the app shows: the way in, or the library. */
@Composable
fun Root(app: Marelle, wanted: String? = null, opened: () -> Unit = {}) = Surface(Modifier.fillMaxSize()) {
    // Lying down, the camera and Android's buttons are on the sides
    Box(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) { Screens(app, wanted, opened) }
}

@Composable
private fun Screens(app: Marelle, wanted: String?, opened: () -> Unit) {
    val current by app.current.collectAsStateWithLifecycle()
    var signingIn by rememberSaveable { mutableStateOf(false) }
    val (account, repository) = current ?: return ConnectPage(app)
    if (signingIn) {
        BackHandler { signingIn = false }
        ConnectPage(app, account.address) { signingIn = false }
    } else {
        // Another account starts on its own home
        key(account) { Shell(app, account, repository, wanted, opened) { signingIn = true } }
    }
}

/** What is open over the tabs, kept as text so it comes back with the app. */
private const val BILAN = "bilan"
private const val ACCOUNT = "account"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Shell(app: Marelle, account: Account, repository: Repository, wanted: String?, opened: () -> Unit, signIn: () -> Unit) {
    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
    var over by rememberSaveable { mutableStateOf<String?>(null) }
    val library by repository.library.collectAsStateWithLifecycle()
    val reach by repository.reach.collectAsStateWithLifecycle()
    val syncing by repository.syncing.collectAsStateWithLifecycle()
    val me by repository.me.collectAsStateWithLifecycle()
    var read by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    fun sync() {
        scope.launch {
            launch { repository.remote.refresh() }
            repository.sync()
            read++
            ResumeWidget.refresh(app)
        }
    }
    LifecycleStartEffect(repository) {
        sync()
        onStopOrDispose {}
    }
    LaunchedEffect(wanted) {
        if (wanted != null) {
            over = wanted
            opened()
        }
    }
    val news = rememberNews(app, repository)
    // Back closes the page, goes home, then leaves
    BackHandler(over != null || tab != Tab.Home) { if (over != null) over = null else tab = Tab.Home }

    val pages = rememberSaveableStateHolder()
    // Read from the phone in a moment: nothing to say meanwhile
    val games = library ?: return Surface(Modifier.fillMaxSize()) {}
    Surface(Modifier.fillMaxSize()) {
        when (val page = over) {
            null -> Scaffold(
                topBar = { Top(tab, me) { over = ACCOUNT } },
                bottomBar = { TabBar(tab) { tab = it } },
            ) { inside ->
                Column(Modifier.padding(inside)) {
                    when (reach) {
                        Reach.Away -> Strip(stringResource(R.string.banner_away), stringResource(R.string.retry), ::sync)
                        Reach.SignedOut -> Strip(stringResource(R.string.banner_signed_out), stringResource(R.string.sign_in), signIn)
                        else -> news.value?.let { said -> Strip(said, stringResource(R.string.news_close)) { news.value = null } }
                    }
                    PullToRefreshBox(syncing, ::sync, Modifier.fillMaxSize()) {
                        pages.SaveableStateProvider(tab) {
                            when (tab) {
                                Tab.Home -> HomePage(repository, games, read, { over = it.key }) { over = BILAN }
                                Tab.Library -> LibraryPage(games) { over = it.key }
                                Tab.Pc -> PcPage(repository.remote, games) { over = it.key }
                                else -> Empty(tab, Modifier)
                            }
                        }
                    }
                }
            }
            BILAN -> BilanPage(repository, games) { over = null }
            ACCOUNT -> AccountPage(account, repository, me, games.waiting, read, app::signOut) { over = null }
            else -> {
                val game = games[page]
                if (game != null) GamePage(repository, game, games.notes[page].orEmpty()) { over = null }
                else Column(Modifier.statusBarsPadding()) {
                    PageTop("") { over = null }
                    Quiet(stringResource(R.string.game_gone), Modifier.padding(16.dp))
                }
            }
        }
    }
}

/** The name of the tab, and the way to the account. */
@Composable
private fun Top(tab: Tab, me: Me?, open: () -> Unit) {
    Row(Modifier.fillMaxWidth().statusBarsPadding().padding(start = 16.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(tab.label), Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
        val name = me?.displayName.orEmpty()
        val words = stringResource(R.string.account)
        Box(
            Modifier.size(48.dp).clip(MaterialTheme.shapes.small).clickable(onClickLabel = words, role = Role.Button, onClick = open).semantics { contentDescription = words },
            Alignment.Center,
        ) {
            Art(me?.profileImageUrl, name.take(1).uppercase(), Modifier.size(40.dp).clearAndSetSemantics {})
        }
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
        Text(
            stringResource(tab.empty),
            Modifier.widthIn(max = 320.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyLarge.copy(lineBreak = LineBreak.Heading),
        )
    }
}
