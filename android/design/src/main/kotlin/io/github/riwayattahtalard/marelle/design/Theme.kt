package io.github.riwayattahtalard.marelle.design

import androidx.compose.foundation.shape.GenericShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val Gabarito = FontFamily(Font(R.font.gabarito_bold, FontWeight.Bold))
private val Onest = FontFamily(
    Font(R.font.onest_regular, FontWeight.Normal),
    Font(R.font.onest_medium, FontWeight.Medium),
    Font(R.font.onest_semibold, FontWeight.SemiBold),
)

private val Colors = darkColorScheme(
    primary = Palette.Citron,
    onPrimary = Palette.OnAccent,
    secondary = Palette.Peach,
    onSecondary = Palette.OnAccent,
    tertiary = Palette.Lilac,
    onTertiary = Palette.OnAccent,
    error = Palette.Coral,
    onError = Palette.OnAccent,
    background = Palette.Ground,
    onBackground = Palette.Ink,
    surface = Palette.Ground,
    onSurface = Palette.Ink,
    surfaceVariant = Palette.Panel,
    onSurfaceVariant = Palette.Mute,
    surfaceContainer = Palette.Panel,
    surfaceContainerHigh = Palette.Raised,
)

private fun title(size: Int) =
    TextStyle(fontFamily = Gabarito, fontWeight = FontWeight.Bold, fontSize = size.sp, lineHeight = (size * 1.2f).sp)

private fun text(size: Int, weight: FontWeight = FontWeight.Normal) =
    TextStyle(fontFamily = Onest, fontWeight = weight, fontSize = size.sp, lineHeight = (size * 1.4f).sp)

private val Type = Typography(
    displayLarge = title(52),
    displayMedium = title(44),
    displaySmall = title(36),
    headlineLarge = title(32),
    headlineMedium = title(28),
    headlineSmall = title(24),
    titleLarge = title(22),
    titleMedium = title(18),
    titleSmall = title(16),
    bodyLarge = text(16),
    bodyMedium = text(15),
    bodySmall = text(13),
    labelLarge = text(15, FontWeight.SemiBold),
    labelMedium = text(12, FontWeight.Medium),
    labelSmall = text(11, FontWeight.Medium),
)

private val Corners = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(11.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(14.dp),
    extraLarge = RoundedCornerShape(14.dp),
)

/** The top of the hopscotch: what is active stands in one. */
val Dome = GenericShape { size, _ ->
    val top = CornerRadius(minOf(size.width / 2, size.height * 0.8f))
    val bottom = CornerRadius(size.height * 0.14f)
    addRoundRect(RoundRect(Rect(0f, 0f, size.width, size.height), top, top, bottom, bottom))
}

/** Marelle is dark on every phone, as on the PC. */
@Composable
fun MarelleTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = Colors, typography = Type, shapes = Corners, content = content)
}
