package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.CategoryShareBar
import app.sisa.tracker.ui.components.CategoryTile
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.formatRupiahFast
import app.sisa.tracker.ui.theme.strokeVector
import uniffi.sisa_core.Entry
import uniffi.sisa_core.MonthSnapshot

@Composable
fun MonthScreen(
    month: MonthSnapshot,
    onBack: () -> Unit,
    onShowMonth: (String) -> Unit,
    onOpenCategory: (String) -> Unit,
    onOpenHistory: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val largest = month.categoryBreakdown.maxOfOrNull { it.amount }?.coerceAtLeast(1L) ?: 1L

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding(),
    ) {
        ScreenTopBar(title = month.title, onBack = onBack) {
            MonthStepButton(SisaGlyphs.ChevronLeft, "Previous month", month.olderDate, onShowMonth)
            MonthStepButton(SisaGlyphs.Chevron, "Next month", month.newerDate, onShowMonth)
        }

        Column(
            verticalArrangement = Arrangement.spacedBy(SisaSpacing.CardGap),
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 12.dp),
        ) {
            MonthTotalCard(month)

            // Where it went
            Column(
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(SisaRadii.Card))
                    .background(colors.card)
                    .padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 16.dp),
            ) {
                Text(
                    text = "Where it went",
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.Bold,
                    fontSize = 18.sp,
                    color = colors.ink,
                )
                Spacer(modifier = Modifier.height(4.dp))
                if (month.categoryBreakdown.isEmpty()) {
                    Text(
                        text = if (month.isCurrent) "No spending yet this month" else "No spending this month",
                        fontFamily = PlusJakartaSans,
                        fontSize = 14.sp,
                        color = colors.muted,
                        modifier = Modifier.padding(vertical = 12.dp),
                    )
                } else {
                    month.categoryBreakdown.forEach { cat ->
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

            Text(
                text = "All history",
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Bold,
                fontSize = 14.sp,
                color = colors.barOk,
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .clip(RoundedCornerShape(SisaRadii.Chip))
                    .clickable(role = Role.Button, onClick = onOpenHistory)
                    .padding(horizontal = 16.dp, vertical = 14.dp),
            )
        }
    }
}

@Composable
private fun MonthTotalCard(month: MonthSnapshot) {
    val colors = SisaThemeTokens.colors
    val left = month.budget.leftMonth
    // A closed month has nothing left to spend, and its cap may never have been recorded.
    val capLine = when {
        !month.isCurrent || !month.budget.hasCap -> null
        left < 0 -> "Over your monthly cap by ${formatRupiahFast(-left)}"
        else -> "${formatRupiahFast(left)} left"
    }
    Column(
        verticalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(SisaRadii.Card))
            .background(colors.card)
            .padding(20.dp),
    ) {
        Text(
            text = if (month.isCurrent) "Spent this month" else "Spent",
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 14.sp,
            color = colors.muted,
        )
        Text(
            text = formatRupiahFast(month.totalSpent),
            fontFamily = BricolageGrotesque,
            fontWeight = FontWeight.ExtraBold,
            fontSize = 40.sp,
            lineHeight = 48.sp,
            color = colors.ink,
        )
        if (capLine != null) MonthNote(capLine, if (left < 0) colors.over else colors.ink)
        if (month.billsToCome > 0) {
            MonthNote("${formatRupiahFast(month.billsToCome)} bills to come", colors.muted)
        }
        month.previousTotal?.let { MonthNote(comparisonText(month, it), colors.muted) }
    }
}

@Composable
private fun MonthNote(text: String, color: Color) {
    Text(
        text = text,
        fontFamily = PlusJakartaSans,
        fontWeight = FontWeight.Medium,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        color = color,
    )
}

private fun comparisonText(month: MonthSnapshot, previous: Long): String {
    val difference = month.totalSpent - previous
    val amount = formatRupiahFast(kotlin.math.abs(difference))
    val against = if (month.isCurrent) "at this point in ${month.previousLabel}" else "in ${month.previousLabel}"
    return when {
        difference == 0L -> "Same as $against"
        difference < 0L -> "$amount less than $against"
        else -> "$amount more than $against"
    }
}

@Composable
private fun MonthStepButton(
    glyph: String,
    label: String,
    targetDate: String?,
    onShowMonth: (String) -> Unit,
) {
    val colors = SisaThemeTokens.colors
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(48.dp)
            .clip(RoundedCornerShape(SisaRadii.IconButton))
            .background(colors.card)
            .clickable(enabled = targetDate != null, role = Role.Button) { targetDate?.let(onShowMonth) }
            .semantics { contentDescription = label },
    ) {
        Icon(
            imageVector = strokeVector(glyph),
            contentDescription = null,
            tint = if (targetDate != null) colors.ink else colors.muted.copy(alpha = 0.4f),
            modifier = Modifier.size(22.dp),
        )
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
