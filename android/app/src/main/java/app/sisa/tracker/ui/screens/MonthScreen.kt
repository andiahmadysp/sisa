package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.CategoryShareBar
import app.sisa.tracker.ui.components.CategoryTile
import app.sisa.tracker.ui.components.WaterTank
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.strokeVector
import uniffi.sisa_core.Entry
import uniffi.sisa_core.MonthSnapshot
import uniffi.sisa_core.formatRupiah

@Composable
fun MonthScreen(
    month: MonthSnapshot,
    formatDayLabel: (String) -> String,
    onBack: () -> Unit,
    onOpenHistory: () -> Unit,
    onEditEntry: (Entry) -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val b = month.budget
    val largest = month.categoryBreakdown.maxOfOrNull { it.amount }?.coerceAtLeast(1L) ?: 1L

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding(),
    ) {
        ScreenTopBar(title = b.periodLabel, onBack = onBack)

        Column(
            verticalArrangement = Arrangement.spacedBy(SisaSpacing.CardGap),
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 12.dp),
        ) {
            WaterTank(
                mood = if (b.leftMonth < 0) uniffi.sisa_core.TankMood.OVER_MONTH else uniffi.sisa_core.TankMood.FINE,
                liquidRatio = b.monthLiquidRatio.toFloat(),
                label = if (b.leftMonth < 0) "Over your monthly cap by" else "Left this month",
                note = "",
                valueText = formatRupiah(kotlin.math.abs(b.leftMonth)),
                subText = if (b.hasCap) "of ${formatRupiah(b.free)} after bills" else "Set a monthly cap",
                height = 212.dp,
                maxWaterHeight = 72.dp,
                compact = true,
            )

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
                        text = "No spending yet this month",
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
                                .heightIn(min = 52.dp),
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

            // Recent entries
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(SisaRadii.Card))
                    .background(colors.card)
                    .padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 16.dp),
            ) {
                Row(
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "Recent",
                        fontFamily = BricolageGrotesque,
                        fontWeight = FontWeight.Bold,
                        fontSize = 18.sp,
                        color = colors.ink,
                    )
                    Text(
                        text = "All history",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 13.sp,
                        color = colors.barOk,
                        modifier = Modifier
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button, onClick = onOpenHistory)
                            .padding(horizontal = 8.dp, vertical = 14.dp),
                    )
                }

                if (month.recentEntries.isEmpty()) {
                    Text(
                        text = "No entries yet",
                        fontFamily = PlusJakartaSans,
                        fontSize = 14.sp,
                        color = colors.muted,
                        modifier = Modifier.padding(vertical = 12.dp),
                    )
                } else {
                    month.recentEntries.forEach { entry ->
                        val sub = if (entry.isEstimate) {
                            "${formatDayLabel(entry.spentOn)} · Not counted"
                        } else {
                            formatDayLabel(entry.spentOn)
                        }
                        EntryRow(
                            entry = entry,
                            subtitle = sub,
                            onClick = { onEditEntry(entry) },
                        )
                    }
                }
            }
            Spacer(modifier = Modifier.height(8.dp))
        }
    }
}

@Composable
fun ScreenTopBar(
    title: String,
    onBack: () -> Unit,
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
    }
}

@Composable
fun EntryRow(
    entry: Entry,
    subtitle: String,
    formattedAmount: String = app.sisa.tracker.ui.theme.formatRupiahFast(entry.amount),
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
