package io.github.riwayattahtalard.marelle.ui

import android.icu.text.RelativeDateTimeFormatter
import android.text.format.DateUtils
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Kind
import io.github.riwayattahtalard.marelle.data.Order
import io.github.riwayattahtalard.marelle.data.PlayStatus
import java.text.NumberFormat
import java.time.Instant
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.util.Locale

@Composable
fun locale(): Locale = LocalConfiguration.current.locales[0]

/** "35 min", "4,5 h", "42 h", as on the PC. */
@Composable
fun hours(seconds: Long): String {
    val minutes = seconds / 60
    if (minutes < 60) return stringResource(R.string.minutes, minutes)
    val number = NumberFormat.getNumberInstance(locale()).apply { maximumFractionDigits = if (minutes < 600) 1 else 0 }
    return stringResource(R.string.hours, number.format(minutes / 60.0))
}

/** "Yesterday", "3 days ago", or the date. */
/** The server's clock may be a little ahead: that is now, too. */
fun ago(at: Instant): String {
    val now = System.currentTimeMillis()
    if (now - at.toEpochMilli() < DateUtils.MINUTE_IN_MILLIS) {
        val word = RelativeDateTimeFormatter.getInstance().format(RelativeDateTimeFormatter.Direction.PLAIN, RelativeDateTimeFormatter.AbsoluteUnit.NOW)
        return word.replaceFirstChar { it.uppercase() }
    }
    return DateUtils.getRelativeTimeSpanString(at.toEpochMilli(), now, DateUtils.MINUTE_IN_MILLIS).toString()
}

@Composable
fun monthName(month: YearMonth): String {
    val locale = locale()
    return month.format(DateTimeFormatter.ofPattern("LLLL yyyy", locale)).replaceFirstChar { it.titlecase(locale) }
}

val PlayStatus.label
    get() = when (this) {
        PlayStatus.Todo -> R.string.status_todo
        PlayStatus.Playing -> R.string.status_playing
        PlayStatus.Finished -> R.string.status_finished
        PlayStatus.Abandoned -> R.string.status_abandoned
    }

val Kind.label
    get() = when (this) {
        Kind.Pc -> R.string.kind_pc
        Kind.Emulation -> R.string.kind_emulation
        Kind.Port -> R.string.kind_port
    }

val Order.label
    get() = when (this) {
        Order.Played -> R.string.order_played
        Order.Name -> R.string.order_name
        Order.Time -> R.string.order_time
        Order.Added -> R.string.order_added
    }

/** The stores' own names, the same in every language. */
fun shopName(shop: String) = when (shop) {
    "steam" -> "Steam"
    "epic" -> "Epic Games"
    "gog" -> "GOG"
    else -> shop.replaceFirstChar { it.uppercase() }
}
