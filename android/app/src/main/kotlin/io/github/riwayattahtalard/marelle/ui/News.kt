package io.github.riwayattahtalard.marelle.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalResources
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.riwayattahtalard.marelle.Marelle
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Event
import io.github.riwayattahtalard.marelle.data.Repository
import kotlinx.coroutines.delay

private const val SHOWN_MS = 8_000L

/** What just happened, in a line, while the app is on the screen. */
@Composable
fun rememberNews(app: Marelle, repository: Repository): MutableState<String?> {
    val news = remember(repository) { mutableStateOf<String?>(null) }
    val owner = LocalLifecycleOwner.current
    val words = LocalResources.current
    LaunchedEffect(repository, owner) {
        suspend fun say(event: Event): String? = when (event.event) {
            "friendRequest" -> event.text("senderId")?.let { repository.nameOf(it) }?.let { words.getString(R.string.news_request, it) }
            "friendGameSession" -> event.text("displayName")?.let { name ->
                event.text("gameTitle")?.let { words.getString(R.string.news_playing, name, it) }
            }
            else -> null
        }
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            repository.listen(app.http) { event -> say(event)?.let { news.value = it } }
        }
    }
    LaunchedEffect(news.value) {
        if (news.value != null) {
            delay(SHOWN_MS)
            news.value = null
        }
    }
    return news
}
