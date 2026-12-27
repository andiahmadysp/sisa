package app.sisa.tracker.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.R

@Immutable
data class SisaColors(
    val paper: Color,
    val card: Color,
    val ink: Color,
    val muted: Color,
    val line: Color,
    val primary: Color,
    val onPrimary: Color,
    val bar: Color,
    val barOk: Color,
    val barLow: Color,
    val over: Color,
    val toast: Color,
    val toastSubtitle: Color,
    val toastUndo: Color,
    val tankOk: Color,
    val waterOk: Color,
    val textOk: Color,
    val softOk: Color,
    val iconOk: Color,
    val tankLow: Color,
    val waterLow: Color,
    val textLow: Color,
    val softLow: Color,
    val iconLow: Color,
    val tankOver: Color,
    val waterOver: Color,
    val textOver: Color,
    val softOver: Color,
    val iconOver: Color,
    val scrim: Color,
)

val LightSisaColors = SisaColors(
    paper = Color(0xFFF4F7F6),
    card = Color(0xFFFFFFFF),
    ink = Color(0xFF14211E),
    muted = Color(0xFF56655F),
    line = Color(0xFFDDE7E3),
    primary = Color(0xFF12604F),
    onPrimary = Color(0xFFFFFFFF),
    bar = Color(0xFF7A958D),
    barOk = Color(0xFF12806A),
    barLow = Color(0xFFA86E00),
    over = Color(0xFFC8362A),
    toast = Color(0xFF17352E),
    toastSubtitle = Color(0xFFB5CBC4),
    toastUndo = Color(0xFF86E3C5),
    tankOk = Color(0xFFE3F3EE),
    waterOk = Color(0xFFACE1CE),
    textOk = Color(0xFF0B3B31),
    softOk = Color(0xFF35594F),
    iconOk = Color(0xFF12806A),
    tankLow = Color(0xFFFDF2DA),
    waterLow = Color(0xFFFFD98F),
    textLow = Color(0xFF4A3300),
    softLow = Color(0xFF6E5212),
    iconLow = Color(0xFFA86E00),
    tankOver = Color(0xFFFBE7E3),
    waterOver = Color(0xFFF3B5AC),
    textOver = Color(0xFF7A1F17),
    softOver = Color(0xFF8E4038),
    iconOver = Color(0xFFC8362A),
    scrim = Color(0x2614211E),
)

val DarkSisaColors = SisaColors(
    paper = Color(0xFF0E1413),
    card = Color(0xFF1A2321),
    ink = Color(0xFFE6EFEC),
    muted = Color(0xFFA9B8B3),
    line = Color(0xFF2C3A36),
    primary = Color(0xFF5CCBA8),
    onPrimary = Color(0xFF06231C),
    bar = Color(0xFF58706A),
    barOk = Color(0xFF5CCBA8),
    barLow = Color(0xFFE8B04A),
    over = Color(0xFFFF8A7C),
    toast = Color(0xFF2A3D37),
    toastSubtitle = Color(0xFFB5CBC4),
    toastUndo = Color(0xFF86E3C5),
    tankOk = Color(0xFF12302A),
    waterOk = Color(0xFF1F5C4B),
    textOk = Color(0xFFE6EFEC),
    softOk = Color(0xFFB4CFC6),
    iconOk = Color(0xFF5CD9B4),
    tankLow = Color(0xFF2F2712),
    waterLow = Color(0xFF6B5014),
    textLow = Color(0xFFFFF0CC),
    softLow = Color(0xFFE5CF97),
    iconLow = Color(0xFFFFC75A),
    tankOver = Color(0xFF3A1C18),
    waterOver = Color(0xFF6B2B25),
    textOver = Color(0xFFFFDAD5),
    softOver = Color(0xFFF0B4AC),
    iconOver = Color(0xFFFF8A7C),
    scrim = Color(0x47000000),
)

object SisaCategoryColors {
    val MealsBg = Color(0xFFFFE1D2)
    val MealsFg = Color(0xFF9A3B12)
    val SnacksBg = Color(0xFFFFEDBA)
    val SnacksFg = Color(0xFF7A5200)
    val CoffeeBg = Color(0xFFF2DFCE)
    val CoffeeFg = Color(0xFF6B4226)
    val GroceriesBg = Color(0xFFDCF2D2)
    val GroceriesFg = Color(0xFF2F6B1F)
    val ShoppingBg = Color(0xFFFFDDEA)
    val ShoppingFg = Color(0xFF9B1D54)
    val PersonalCareBg = Color(0xFFD9F1F4)
    val PersonalCareFg = Color(0xFF0F5F6B)
    val HealthBg = Color(0xFFFFE3E0)
    val HealthFg = Color(0xFFA02A1F)
    val TransportBg = Color(0xFFDAE7FF)
    val TransportFg = Color(0xFF1D4E9E)
    val BillsBg = Color(0xFFE8DFFB)
    val BillsFg = Color(0xFF4B2F8F)
    val SubscriptionsBg = Color(0xFFE0E4FF)
    val SubscriptionsFg = Color(0xFF303A9F)
    val EntertainmentBg = Color(0xFFF1E0FA)
    val EntertainmentFg = Color(0xFF6C2C8C)
    val TransferBg = Color(0xFFE9E9E4)
    val TransferFg = Color(0xFF4C4C3F)
    val OtherBg = Color(0xFFE3EAE7)
    val OtherFg = Color(0xFF45544F)
}

val LocalSisaColors = staticCompositionLocalOf { LightSisaColors }

@OptIn(ExperimentalTextApi::class)
val BricolageGrotesque = FontFamily(
    Font(
        R.font.bricolage_grotesque,
        weight = FontWeight.Bold,
        variationSettings = FontVariation.Settings(FontVariation.weight(700)),
    ),
    Font(
        R.font.bricolage_grotesque,
        weight = FontWeight.ExtraBold,
        variationSettings = FontVariation.Settings(FontVariation.weight(800)),
    ),
)

@OptIn(ExperimentalTextApi::class)
val PlusJakartaSans = FontFamily(
    Font(
        R.font.plus_jakarta_sans,
        weight = FontWeight.Medium,
        variationSettings = FontVariation.Settings(FontVariation.weight(500)),
    ),
    Font(
        R.font.plus_jakarta_sans,
        weight = FontWeight.SemiBold,
        variationSettings = FontVariation.Settings(FontVariation.weight(600)),
    ),
    Font(
        R.font.plus_jakarta_sans,
        weight = FontWeight.Bold,
        variationSettings = FontVariation.Settings(FontVariation.weight(700)),
    ),
)

object SisaRadii {
    val Tank = 36.dp
    val Card = 32.dp
    val Sheet = 32.dp
    val Picker = 28.dp
    val Toast = 26.dp
    val Field = 24.dp
    val ActionButton = 24.dp
    val Banner = 24.dp
    val Button = 20.dp
    val IconButton = 18.dp
    val Chip = 16.dp
    val Pill = 14.dp
    val Tile = 14.dp
}

object SisaSpacing {
    val ScreenMargin = 16.dp
    val CardGap = 12.dp
    val Grid = 4.dp
}

private val SisaTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = BricolageGrotesque,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 68.sp,
        lineHeight = 76.sp,
        letterSpacing = (-1.5).sp,
        fontFeatureSettings = "tnum",
    ),
    headlineMedium = TextStyle(
        fontFamily = BricolageGrotesque,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 48.sp,
        lineHeight = 52.sp,
        fontFeatureSettings = "tnum",
    ),
    titleLarge = TextStyle(
        fontFamily = BricolageGrotesque,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 30.sp,
        fontFeatureSettings = "tnum",
    ),
    titleMedium = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Bold,
        fontSize = 18.sp,
        lineHeight = 24.sp,
        fontFeatureSettings = "tnum",
    ),
    bodyLarge = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Medium,
        fontSize = 16.sp,
        lineHeight = 24.sp,
        fontFeatureSettings = "tnum",
    ),
    bodyMedium = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Medium,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontFeatureSettings = "tnum",
    ),
    bodySmall = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontFeatureSettings = "tnum",
    ),
    labelLarge = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Bold,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontFeatureSettings = "tnum",
    ),
    labelSmall = TextStyle(
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        fontFeatureSettings = "tnum",
    ),
)

@Composable
fun SisaTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val palette = if (darkTheme) DarkSisaColors else LightSisaColors
    val m3 = if (darkTheme) {
        darkColorScheme(
            primary = palette.primary,
            onPrimary = palette.onPrimary,
            background = palette.paper,
            onBackground = palette.ink,
            surface = palette.card,
            onSurface = palette.ink,
            surfaceVariant = palette.line,
            onSurfaceVariant = palette.muted,
            error = palette.over,
        )
    } else {
        lightColorScheme(
            primary = palette.primary,
            onPrimary = palette.onPrimary,
            background = palette.paper,
            onBackground = palette.ink,
            surface = palette.card,
            onSurface = palette.ink,
            surfaceVariant = palette.line,
            onSurfaceVariant = palette.muted,
            error = palette.over,
        )
    }

    CompositionLocalProvider(LocalSisaColors provides palette) {
        MaterialTheme(
            colorScheme = m3,
            typography = SisaTypography,
            content = content,
        )
    }
}

object SisaThemeTokens {
    val colors: SisaColors
        @Composable get() = LocalSisaColors.current
}

/** Zero-FFI rupiah formatter matching core/src/money.rs::format_rp (avoids JNA overhead during LazyColumn scroll). */
fun formatRupiahFast(value: Long): String {
    val neg = value < 0L
    val digits = if (value == Long.MIN_VALUE) "9223372036854775808" else kotlin.math.abs(value).toString()
    val len = digits.length
    val sb = StringBuilder(len + len / 3 + 3)
    if (neg) sb.append('-')
    sb.append("Rp")
    val firstGroup = len % 3
    for (i in 0 until len) {
        if (i > 0 && (i - firstGroup) % 3 == 0) sb.append(',')
        sb.append(digits[i])
    }
    return sb.toString()
}
