package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.CategoryShareBar
import app.sisa.tracker.ui.components.CategoryTile
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaCategories
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.formatRupiahFast
import app.sisa.tracker.ui.theme.strokeVector
import java.time.LocalDate
import uniffi.sisa_core.CategoryTotal
import uniffi.sisa_core.Entry
import uniffi.sisa_core.Period
import uniffi.sisa_core.SpendingReport

@Composable
fun MonthScreen(
    report: SpendingReport,
    entryMonths: List<String>,
    todayIso: String,
    onBack: () -> Unit,
    onShowPeriod: (Period) -> Unit,
    onOpenCategory: (String) -> Unit,
    onOpenHistory: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val largest = report.categoryBreakdown.maxOfOrNull { it.amount }?.coerceAtLeast(1L) ?: 1L
    var showPeriodSheet by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding(),
    ) {
        ScreenTopBar(title = report.title, onBack = onBack)

        Column(
            verticalArrangement = Arrangement.spacedBy(SisaSpacing.CardGap),
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 12.dp),
        ) {
            MonthTotalCard(report, onPickPeriod = { showPeriodSheet = true })

            // Where it went
            Column(
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(SisaRadii.Card))
                    .background(colors.card)
                    .padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 16.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "Where it went",
                        fontFamily = BricolageGrotesque,
                        fontWeight = FontWeight.Bold,
                        fontSize = 18.sp,
                        color = colors.ink,
                    )
                    // Shifted by its own padding so the words line up with the amounts below.
                    Text(
                        text = "All history",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 14.sp,
                        color = colors.muted,
                        modifier = Modifier
                            .offset(x = 12.dp)
                            .clip(RoundedCornerShape(SisaRadii.Chip))
                            .clickable(role = Role.Button, onClick = onOpenHistory)
                            .heightIn(min = 48.dp)
                            .padding(horizontal = 12.dp)
                            .wrapContentHeight(),
                    )
                }
                if (report.categoryBreakdown.isEmpty()) {
                    Text(
                        text = "No spending here yet",
                        fontFamily = PlusJakartaSans,
                        fontSize = 14.sp,
                        color = colors.muted,
                        modifier = Modifier.padding(vertical = 12.dp),
                    )
                }
                report.categoryBreakdown.forEach { cat ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 52.dp)
                            .clickable(role = Role.Button) { onOpenCategory(cat.categoryId) },
                    ) {
                        CategoryTile(
                            categoryId = cat.categoryId,
                            size = 36.dp,
                            cornerRadius = 13.dp,
                            iconSize = 18.dp,
                        )
                        Column(
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Row(
                                horizontalArrangement = Arrangement.SpaceBetween,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text(
                                    text = cat.label,
                                    fontFamily = PlusJakartaSans,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Medium,
                                    color = colors.ink,
                                )
                                Text(
                                    text = cat.amountShort,
                                    fontFamily = PlusJakartaSans,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = colors.ink,
                                )
                            }
                            CategoryShareBar(fraction = cat.amount.toFloat() / largest.toFloat())
                        }
                    }
                }
            }
        }
    }

    if (showPeriodSheet) {
        PeriodSheet(
            initial = report.period,
            entryMonths = entryMonths,
            today = remember(todayIso) { LocalDate.parse(todayIso) },
            confirmVerb = "Show",
            onDismiss = { showPeriodSheet = false },
            onPick = {
                onShowPeriod(it)
                showPeriodSheet = false
            },
        )
    }
}

@Composable
private fun MonthTotalCard(report: SpendingReport, onPickPeriod: () -> Unit) {
    val colors = SisaThemeTokens.colors
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(SisaRadii.Card))
            .background(colors.card)
            .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 24.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            modifier = Modifier
                .clip(RoundedCornerShape(SisaRadii.Chip))
                .clickable(role = Role.Button, onClickLabel = "Pick months or dates", onClick = onPickPeriod)
                .heightIn(min = 48.dp),
        ) {
            Text(
                text = report.label,
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                color = colors.ink,
            )
            Icon(
                imageVector = strokeVector(SisaGlyphs.ChevronDown),
                contentDescription = null,
                tint = colors.ink,
                modifier = Modifier.size(18.dp),
            )
        }
        Text(
            text = formatRupiahFast(report.totalSpent),
            fontFamily = BricolageGrotesque,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 44.sp,
            lineHeight = 48.sp,
            color = colors.ink,
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 24.sp, maxFontSize = 44.sp),
        )
        val sentence = remember(report) { reportSentence(report.totalSpent, report.categoryBreakdown) }
        if (sentence != null) {
            Text(
                text = buildAnnotatedString {
                    sentence.split('*').forEachIndexed { index, part ->
                        if (index % 2 == 0) {
                            append(part)
                        } else {
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = colors.ink)) { append(part) }
                        }
                    }
                },
                fontFamily = PlusJakartaSans,
                fontSize = 15.sp,
                lineHeight = 22.sp,
                color = colors.muted,
                modifier = Modifier.padding(top = 8.dp),
            )
        }
    }
}

/** One plain sentence about the biggest categories, with their names between asterisks. */
internal fun reportSentence(total: Long, breakdown: List<CategoryTotal>): String? {
    val named = breakdown.filter { it.categoryId != SisaCategories.Uncategorized.code }
    val first = named.firstOrNull() ?: return null
    val second = named.getOrNull(1)
    val firstName = "*${first.label.lowercase()}*"
    val secondName = "*${second?.label?.lowercase()}*"
    return when {
        breakdown.size == 1 -> "All of it was $firstName"
        first.amount * 2 > total -> "More than half was $firstName"
        second != null && (first.amount + second.amount) * 2 > total -> "Mostly $firstName and $secondName"
        // Entries without a category add up to more, so naming a biggest one would be wrong.
        breakdown.first().categoryId != first.categoryId -> null
        second != null -> "The biggest was $firstName, then $secondName"
        else -> "The biggest was $firstName"
    }
}

@Composable
fun ScreenTopBar(
    title: String,
    onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val colors = SisaThemeTokens.colors
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .height(60.dp)
            .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 6.dp),
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(SisaRadii.IconButton))
                .background(colors.card)
                .clickable(role = Role.Button, onClick = onBack)
                .semantics { contentDescription = "Back" },
        ) {
            Icon(
                imageVector = strokeVector(SisaGlyphs.Back),
                contentDescription = null,
                tint = colors.ink,
                modifier = Modifier.size(22.dp),
            )
        }
        Text(
            text = title,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Bold,
            fontSize = 18.sp,
            color = colors.ink,
            modifier = Modifier.weight(1f),
        )
        actions()
    }
}

@Composable
fun EntryRow(
    entry: Entry,
    subtitle: String,
    formattedAmount: String = formatRupiahFast(entry.amount),
    onClick: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
    ) {
        CategoryTile(
            categoryId = entry.categoryId,
            size = 36.dp,
            cornerRadius = 13.dp,
            iconSize = 18.dp,
            isEstimate = entry.isEstimate,
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = if (entry.isEstimate) "Estimated day" else entry.name,
                fontFamily = PlusJakartaSans,
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                lineHeight = 20.sp,
                color = colors.ink,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                fontFamily = PlusJakartaSans,
                fontSize = 12.sp,
                lineHeight = 16.sp,
                color = colors.muted,
                maxLines = 1,
            )
        }
        Text(
            text = formattedAmount,
            fontFamily = PlusJakartaSans,
            fontSize = 14.sp,
            fontWeight = FontWeight.Bold,
            color = colors.ink,
        )
    }
}
