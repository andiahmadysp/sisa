package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.SisaSheet
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.strokeVector
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.util.Locale
import uniffi.sisa_core.Period

private val MonthName = DateTimeFormatter.ofPattern("MMM", Locale.ENGLISH)
private val FullMonthName = DateTimeFormatter.ofPattern("MMMM", Locale.ENGLISH)

/** Picks one or several months, a whole year, or a date range. */
@Composable
internal fun PeriodSheet(
    initial: Period,
    entryMonths: List<String>,
    today: LocalDate,
    confirmVerb: String,
    onDismiss: () -> Unit,
    onPick: (Period) -> Unit,
    offerAllTime: Boolean = false,
) {
    val colors = SisaThemeTokens.colors
    var picked by remember { mutableStateOf(initial.months.toSet()) }
    var year by remember {
        mutableIntStateOf(initial.months.maxOrNull()?.let { YearMonth.parse(it).year } ?: today.year)
    }
    var showDates by remember { mutableStateOf(false) }

    val years = (entryMonths + initial.months).map { YearMonth.parse(it).year } + today.year
    val yearMonths = entryMonths.filter { YearMonth.parse(it).year == year }
    val wholeYear = yearMonths.isNotEmpty() && picked.containsAll(yearMonths)

    SisaSheet(onDismiss = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = "Pick months",
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp,
                    color = colors.ink,
                    modifier = Modifier.weight(1f),
                )
                YearStep(SisaGlyphs.ChevronLeft, "Previous year", enabled = year > years.min()) { year-- }
                Text(
                    text = year.toString(),
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 16.sp,
                    color = colors.ink,
                )
                YearStep(SisaGlyphs.Chevron, "Next year", enabled = year < years.max()) { year++ }
            }

            Column(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(top = 12.dp),
            ) {
                (1..12).chunked(4).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        row.forEach { number ->
                            val month = YearMonth.of(year, number)
                            val key = month.toString()
                            val selected = key in picked
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .height(56.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Chip))
                                    .background(if (selected) colors.primary else colors.paper)
                                    .toggleable(
                                        value = selected,
                                        enabled = selected || key in entryMonths,
                                        role = Role.Checkbox,
                                    ) { picked = if (it) picked + key else picked - key }
                                    .semantics { contentDescription = month.format(FullMonthName) },
                            ) {
                                Text(
                                    text = month.format(MonthName),
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 15.sp,
                                    color = when {
                                        selected -> colors.onPrimary
                                        key in entryMonths -> colors.ink
                                        else -> colors.muted.copy(alpha = 0.4f)
                                    },
                                )
                            }
                        }
                    }
                }
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(top = 24.dp),
            ) {
                QuietButton(
                    label = "All of $year",
                    selected = wholeYear,
                    enabled = yearMonths.isNotEmpty(),
                    modifier = Modifier.weight(1f),
                ) { picked = if (wholeYear) picked - yearMonths.toSet() else picked + yearMonths }
                QuietButton(
                    label = "Pick dates",
                    glyph = SisaGlyphs.ViewByDay,
                    modifier = Modifier.weight(1f),
                ) { showDates = true }
            }
            if (offerAllTime) {
                QuietButton(
                    label = "All time",
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 8.dp),
                ) { onPick(Period(months = emptyList(), dateFrom = null, dateTo = null)) }
            }

            Button(
                onClick = { onPick(Period(months = picked.sorted(), dateFrom = null, dateTo = null)) },
                enabled = picked.isNotEmpty(),
                shape = RoundedCornerShape(SisaRadii.Button),
                colors = ButtonDefaults.buttonColors(
                    containerColor = colors.primary,
                    contentColor = colors.onPrimary,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 24.dp)
                    .height(56.dp),
            ) {
                Text(
                    text = when (picked.size) {
                        0 -> "Pick a month"
                        1 -> "$confirmVerb ${YearMonth.parse(picked.first()).format(FullMonthName)}"
                        else -> "$confirmVerb ${picked.size} months"
                    },
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                )
            }
        }
    }

    if (showDates) {
        SisaDateRangePickerDialog(
            initialStartIso = initial.dateFrom,
            initialEndIso = initial.dateTo,
            today = today,
            onDismiss = { showDates = false },
            onConfirm = { start, end ->
                showDates = false
                onPick(Period(months = emptyList(), dateFrom = start.toString(), dateTo = end.toString()))
            },
        )
    }
}

@Composable
private fun YearStep(glyph: String, label: String, enabled: Boolean, onClick: () -> Unit) {
    val colors = SisaThemeTokens.colors
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(48.dp)
            .clip(RoundedCornerShape(SisaRadii.IconButton))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
    ) {
        Icon(
            imageVector = strokeVector(glyph),
            contentDescription = null,
            tint = if (enabled) colors.ink else colors.muted.copy(alpha = 0.4f),
            modifier = Modifier.size(20.dp),
        )
    }
}

@Composable
internal fun QuietButton(
    label: String,
    modifier: Modifier = Modifier,
    glyph: String? = null,
    selected: Boolean = false,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val content = when {
        !enabled -> colors.muted.copy(alpha = 0.4f)
        selected -> colors.onPrimary
        else -> colors.ink
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
        modifier = modifier
            .height(56.dp)
            .clip(RoundedCornerShape(SisaRadii.Button))
            .background(if (selected) colors.primary else colors.paper)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
    ) {
        if (glyph != null) {
            Icon(
                imageVector = strokeVector(glyph),
                contentDescription = null,
                tint = content,
                modifier = Modifier.size(18.dp),
            )
        }
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 15.sp,
            color = content,
        )
    }
}
