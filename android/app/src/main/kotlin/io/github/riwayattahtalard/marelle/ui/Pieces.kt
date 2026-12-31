package io.github.riwayattahtalard.marelle.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import io.github.riwayattahtalard.marelle.R
import kotlinx.coroutines.delay

/** A picture of a game; its name stands there while there is none. */
@Composable
fun Art(url: String?, title: String, modifier: Modifier = Modifier, shape: Shape = MaterialTheme.shapes.medium) {
    var shown by remember(url) { mutableStateOf(false) }
    Box(modifier.clip(shape).background(MaterialTheme.colorScheme.surfaceContainerHigh), Alignment.Center) {
        if (!shown) {
            Text(
                title,
                Modifier.padding(8.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.labelMedium,
            )
        }
        if (url != null) AsyncImage(url, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, onSuccess = { shown = true })
    }
}

@Composable
fun Heading(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)

@Composable
fun Quiet(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)

@Composable
fun Panel(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Surface(modifier.fillMaxWidth(), MaterialTheme.shapes.large, MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.onSurface) {
        Column(Modifier.padding(16.dp), Arrangement.spacedBy(8.dp), content = content)
    }
}

/** A square of the hopscotch with a number in it. */
@Composable
fun Figure(value: String, words: String, modifier: Modifier = Modifier) {
    Surface(modifier, MaterialTheme.shapes.large, MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.onSurface) {
        Column(Modifier.semantics(mergeDescendants = true) {}.padding(14.dp)) {
            Text(value, style = MaterialTheme.typography.titleLarge)
            Text(words, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** One choice among several, or one that is on or off by itself ([alone]). */
@Composable
fun Choice(text: String, chosen: Boolean, modifier: Modifier = Modifier, accent: Color = MaterialTheme.colorScheme.primary, alone: Boolean = false, choose: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val touch = if (alone) Modifier.toggleable(chosen, role = Role.Checkbox) { choose() } else Modifier.selectable(chosen, role = Role.RadioButton, onClick = choose)
    // 48 dp to touch around a smaller face
    Box(modifier.heightIn(min = 48.dp).then(touch), Alignment.Center) {
        Text(
            text,
            Modifier
                .clip(MaterialTheme.shapes.small)
                .background(if (chosen) accent else colors.surfaceContainer)
                .padding(horizontal = 14.dp, vertical = 9.dp),
            color = if (chosen) colors.onPrimary else colors.onSurface,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}

@Composable
fun Sign(@DrawableRes icon: Int, words: String, modifier: Modifier = Modifier, enabled: Boolean = true, click: () -> Unit) {
    IconButton(click, modifier, enabled) { Icon(painterResource(icon), words, Modifier.size(24.dp)) }
}

/** How long the second press is waited for. */
private const val ARMED_MS = 6_000L

/** A finger that bounces is one press. */
private const val BOUNCE_MS = 500L

/** [sure]: what it says after a first press, when it takes two. */
@Composable
fun Press(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, first: Boolean = false, sure: String? = null, act: () -> Unit) {
    var armed by remember(text, sure) { mutableStateOf(false) }
    var settled by remember(text, sure) { mutableStateOf(false) }
    if (armed) {
        LaunchedEffect(Unit) {
            delay(BOUNCE_MS)
            settled = true
            delay(ARMED_MS)
            armed = false
        }
    }
    val colors = MaterialTheme.colorScheme
    Button(
        {
            if (sure != null && !armed) {
                settled = false
                armed = true
            } else if (sure == null || settled) {
                armed = false
                act()
            }
        },
        modifier.heightIn(min = 48.dp),
        enabled,
        MaterialTheme.shapes.small,
        when {
            armed -> ButtonDefaults.buttonColors(colors.error, colors.onError)
            first -> ButtonDefaults.buttonColors()
            else -> ButtonDefaults.buttonColors(colors.surfaceContainerHigh, colors.onSurface)
        },
    ) { Text(if (armed) sure.orEmpty() else text, textAlign = TextAlign.Center) }
}

/** The top of a page opened over the tabs. */
@Composable
fun PageTop(title: String, back: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Sign(R.drawable.ic_back, stringResource(R.string.back), click = back)
        Text(title, Modifier.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.headlineSmall)
    }
}

/** A name and what it is worth, on one line. */
@Composable
fun Line(name: String, value: String, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(12.dp)) {
        Text(name, Modifier.weight(1f), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Text(value, textAlign = TextAlign.End, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
fun Strip(text: String, action: String? = null, act: () -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(horizontal = 16.dp, vertical = 10.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
        if (action != null) {
            Text(
                action,
                Modifier.clip(MaterialTheme.shapes.small).clickable(role = Role.Button, onClick = act).padding(8.dp),
                color = MaterialTheme.colorScheme.primary,
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}
