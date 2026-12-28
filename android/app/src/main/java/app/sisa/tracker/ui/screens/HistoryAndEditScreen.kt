package app.sisa.tracker.ui.screens

import android.app.DatePickerDialog
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DateRangePicker
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDateRangePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.HistoryPeriodFilter
import app.sisa.tracker.SisaDateFormats
import app.sisa.tracker.ToastState
import app.sisa.tracker.sisaCycleBounds
import app.sisa.tracker.ui.components.CategoryPill
import app.sisa.tracker.ui.components.CategoryTile
import app.sisa.tracker.ui.components.SisaSheet
import app.sisa.tracker.ui.components.ThousandsSeparators
import app.sisa.tracker.ui.components.amountDigits
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaCategories
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.formatRupiahFast
import app.sisa.tracker.ui.theme.strokeVector
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import uniffi.sisa_core.Entry
import uniffi.sisa_core.EntryFilter
import uniffi.sisa_core.ExportPreview
import uniffi.sisa_core.ExportSheets
import uniffi.sisa_core.HistoryDayGroup
import uniffi.sisa_core.HistoryNameGroup

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun HistoryScreen(
    query: String,
    periodFilter: HistoryPeriodFilter,
    customFrom: String?,
    customTo: String?,
    reportTitle: String?,
    selectedCategoryId: String?,
    periodStartDay: Int,
    todayIso: String,
    groupByDay: Boolean,
    dayGroups: List<HistoryDayGroup>,
    nameGroups: List<HistoryNameGroup>,
    totalSpent: Long,
    entryCount: Long,
    toast: ToastState?,
    entryMonths: List<String>,
    exportFilter: () -> EntryFilter,
    onOpenExport: () -> Unit,
    exportPreview: suspend (EntryFilter) -> ExportPreview,
    exportExcel: suspend (EntryFilter, ExportSheets, String) -> Boolean,
    onBack: () -> Unit,
    onQueryChange: (String) -> Unit,
    onApplyFilters: (HistoryPeriodFilter, String?, String?, String?) -> Unit,
    onResetAllFilters: () -> Unit,
    onGroupChange: (Boolean) -> Unit,
    onNameClick: (String) -> Unit,
    onEditEntry: (Entry) -> Unit,
    onUndo: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    var showFilterSheet by remember { mutableStateOf(false) }
    var showExportSheet by remember { mutableStateOf(false) }

    val activeFilterCount = (if (periodFilter != HistoryPeriodFilter.ALL_TIME) 1 else 0) +
        (if (selectedCategoryId != null) 1 else 0)
    val hasFilter = activeFilterCount > 0
    val hasFilterOrQuery = hasFilter || query.isNotBlank()
    val selectedCategoryLook = selectedCategoryId?.let { SisaCategories.look(it) }
    val today = remember(todayIso) {
        runCatching { LocalDate.parse(todayIso) }
            .getOrDefault(LocalDate.now(SisaDateFormats.jakartaZone))
    }
    val thisCycle = remember(today, periodStartDay) { sisaCycleBounds(today, periodStartDay) }
    val lastCycle = remember(thisCycle, periodStartDay) {
        sisaCycleBounds(thisCycle.first.minusDays(1), periodStartDay)
    }
    val activePeriodLabel = when (periodFilter) {
        HistoryPeriodFilter.ALL_TIME -> null
        HistoryPeriodFilter.THIS_CYCLE -> formatShortDateRange(thisCycle.first, thisCycle.second)
        HistoryPeriodFilter.LAST_CYCLE -> formatShortDateRange(lastCycle.first, lastCycle.second)
        HistoryPeriodFilter.CUSTOM -> formatIsoRange(customFrom, customTo)
        HistoryPeriodFilter.REPORT -> reportTitle
    }
    val totalSpentText = remember(totalSpent) { formatRupiahFast(totalSpent) }
    val dayItems = remember(dayGroups) { buildHistoryDayItems(dayGroups) }
    val nameItems = remember(nameGroups) { buildHistoryNameItems(nameGroups) }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding()
            .imePadding(),
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            ScreenTopBar(title = "History", onBack = onBack)

            Column(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 8.dp),
            ) {
                // Single compact row: [ Search ] [ Export icon ] [ Filter icon ] [ View toggle icon ]
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    BasicTextField(
                        value = query,
                        onValueChange = onQueryChange,
                        singleLine = true,
                        textStyle = TextStyle(
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Medium,
                            fontSize = 15.sp,
                            color = colors.ink,
                        ),
                        cursorBrush = SolidColor(colors.barOk),
                        decorationBox = { inner ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(48.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Button))
                                    .background(colors.card)
                                    .padding(start = 14.dp, end = if (query.isNotEmpty()) 0.dp else 14.dp),
                            ) {
                                Icon(
                                    imageVector = strokeVector(SisaGlyphs.Search, 2f),
                                    contentDescription = null,
                                    tint = colors.muted,
                                    modifier = Modifier.size(18.dp),
                                )
                                Box(
                                    contentAlignment = Alignment.CenterStart,
                                    modifier = Modifier.weight(1f),
                                ) {
                                    if (query.isEmpty()) {
                                        Text(
                                            text = "Search a name",
                                            fontFamily = PlusJakartaSans,
                                            fontSize = 15.sp,
                                            color = colors.muted,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    inner()
                                }
                                if (query.isNotEmpty()) {
                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .size(48.dp)
                                            .clip(CircleShape)
                                            .clickable(role = Role.Button) { onQueryChange("") }
                                            .semantics { contentDescription = "Clear search" },
                                    ) {
                                        Icon(
                                            imageVector = strokeVector(SisaGlyphs.Close, 2f),
                                            contentDescription = null,
                                            tint = colors.muted,
                                            modifier = Modifier.size(16.dp),
                                        )
                                    }
                                }
                            }
                        },
                        modifier = Modifier.weight(1f),
                    )

                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(48.dp)
                            .clip(RoundedCornerShape(SisaRadii.IconButton))
                            .background(colors.card)
                            .clickable(role = Role.Button) {
                                onOpenExport()
                                showExportSheet = true
                            }
                            .semantics { contentDescription = "Export to Excel" },
                    ) {
                        Icon(
                            imageVector = strokeVector(SisaGlyphs.Export, 2f),
                            contentDescription = null,
                            tint = colors.ink,
                            modifier = Modifier.size(20.dp),
                        )
                    }

                    // Filter icon button with unclipped BadgedBox corner badge (never overlaps funnel icon).
                    Box(modifier = Modifier.size(48.dp)) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .fillMaxSize()
                                .clip(RoundedCornerShape(SisaRadii.IconButton))
                                .background(if (hasFilter) colors.tankOk else colors.card)
                                .clickable(role = Role.Button) { showFilterSheet = true }
                                .semantics {
                                    contentDescription = if (hasFilter) {
                                        "Filter history, $activeFilterCount active"
                                    } else {
                                        "Filter history"
                                    }
                                },
                        ) {
                            Icon(
                                imageVector = strokeVector(SisaGlyphs.Filter, 2f),
                                contentDescription = null,
                                tint = if (hasFilter) colors.primary else colors.ink,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                        if (hasFilter) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .offset(x = 4.dp, y = (-4).dp)
                                    .size(20.dp)
                                    .clip(CircleShape)
                                    .background(colors.primary)
                                    .border(2.dp, colors.paper, CircleShape),
                            ) {
                                Text(
                                    text = activeFilterCount.toString(),
                                    textAlign = TextAlign.Center,
                                    style = TextStyle(
                                        fontFamily = PlusJakartaSans,
                                        fontWeight = FontWeight.Bold,
                                        fontSize = 11.sp,
                                        lineHeight = 11.sp,
                                        color = colors.onPrimary,
                                        platformStyle = PlatformTextStyle(includeFontPadding = false),
                                    ),
                                )
                            }
                        }
                    }

                    // View mode toggle icon button (By day <-> By name)
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(48.dp)
                            .clip(RoundedCornerShape(SisaRadii.IconButton))
                            .background(if (!groupByDay) colors.tankOk else colors.card)
                            .clickable(role = Role.Button) { onGroupChange(!groupByDay) }
                            .semantics {
                                contentDescription = if (groupByDay) {
                                    "Grouped by day. Switch to by name."
                                } else {
                                    "Grouped by name. Switch to by day."
                                }
                            },
                    ) {
                        Icon(
                            imageVector = strokeVector(
                                if (groupByDay) SisaGlyphs.ViewByDay else SisaGlyphs.ViewByName,
                                2f,
                            ),
                            contentDescription = null,
                            tint = if (!groupByDay) colors.primary else colors.ink,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }

                // Compact active summary bar (0dp when default)
                if (hasFilterOrQuery) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 4.dp),
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            val scopeText = buildList {
                                if (activePeriodLabel != null) add(activePeriodLabel)
                                if (selectedCategoryLook != null) add(selectedCategoryLook.label)
                            }.joinToString(", ")
                            if (scopeText.isNotEmpty()) {
                                Text(
                                    text = scopeText,
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 12.sp,
                                    color = colors.ink,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Text(
                                text = "$entryCount ${if (entryCount == 1L) "entry" else "entries"} ($totalSpentText)",
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.Medium,
                                fontSize = 12.sp,
                                color = colors.muted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (entryCount > 0L) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .heightIn(min = 48.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Chip))
                                    .clickable(role = Role.Button, onClick = onResetAllFilters)
                                    .padding(horizontal = 10.dp),
                            ) {
                                Text(
                                    text = "Reset",
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 13.sp,
                                    color = colors.barOk,
                                )
                            }
                        }
                    }
                }
            }

            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(0.dp),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(
                    start = SisaSpacing.ScreenMargin,
                    end = SisaSpacing.ScreenMargin,
                    top = 4.dp,
                    bottom = if (toast != null) 104.dp else 24.dp,
                ),
                modifier = Modifier.weight(1f),
            ) {
                if (groupByDay) {
                    if (dayItems.isEmpty()) {
                        item(key = "empty_day", contentType = "empty") {
                            HistoryEmptyState(
                                filtered = hasFilterOrQuery,
                                onReset = onResetAllFilters,
                            )
                        }
                    } else {
                        // Flatten every day header and entry row so large days recycle individually without scroll jank.
                        items(
                            items = dayItems,
                            key = { it.key },
                            contentType = { it.contentType },
                        ) { row ->
                            when (row) {
                                is HistoryDayListItem.Header -> Row(
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(HistoryCardTopShape)
                                        .background(colors.card)
                                        .padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 4.dp),
                                ) {
                                    Text(
                                        text = row.label,
                                        fontFamily = PlusJakartaSans,
                                        fontWeight = FontWeight.Bold,
                                        fontSize = 13.sp,
                                        color = colors.muted,
                                    )
                                    Text(
                                        text = row.totalText,
                                        fontFamily = PlusJakartaSans,
                                        fontWeight = FontWeight.Bold,
                                        fontSize = 13.sp,
                                        color = colors.muted,
                                    )
                                }
                                is HistoryDayListItem.EntryItem -> Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(if (row.isLast) HistoryCardBottomShape else HistoryCardMiddleShape)
                                        .background(colors.card)
                                        .padding(
                                            start = 20.dp,
                                            end = 20.dp,
                                            bottom = if (row.isLast) 12.dp else 0.dp,
                                        ),
                                ) {
                                    EntryRow(
                                        entry = row.entry,
                                        subtitle = row.subtitle,
                                        formattedAmount = row.amountText,
                                        onClick = { onEditEntry(row.entry) },
                                    )
                                }
                                is HistoryDayListItem.SpacerGap -> Spacer(
                                    modifier = Modifier.height(SisaSpacing.CardGap),
                                )
                            }
                        }
                    }
                } else {
                    if (nameItems.isEmpty()) {
                        item(key = "empty_name", contentType = "empty") {
                            HistoryEmptyState(
                                filtered = hasFilterOrQuery,
                                onReset = onResetAllFilters,
                            )
                        }
                    } else {
                        items(
                            items = nameItems,
                            key = { it.item.name },
                            contentType = { "name_row" },
                        ) { row ->
                            val shape = when {
                                row.isFirst && row.isLast -> HistoryCardSingleShape
                                row.isFirst -> HistoryCardTopShape
                                row.isLast -> HistoryCardBottomShape
                                else -> HistoryCardMiddleShape
                            }
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(shape)
                                    .background(colors.card)
                                    .clickable(role = Role.Button) {
                                        onNameClick(row.item.name)
                                    }
                                    .padding(
                                        start = 20.dp,
                                        end = 20.dp,
                                        top = if (row.isFirst) 16.dp else 6.dp,
                                        bottom = if (row.isLast) 16.dp else 6.dp,
                                    )
                                    .heightIn(min = 48.dp),
                            ) {
                                CategoryTile(
                                    categoryId = row.item.categoryId,
                                    size = 36.dp,
                                    cornerRadius = 13.dp,
                                    iconSize = 18.dp,
                                )
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = row.item.name,
                                        fontFamily = PlusJakartaSans,
                                        fontSize = 14.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        color = colors.ink,
                                    )
                                    Text(
                                        text = row.countText,
                                        fontFamily = PlusJakartaSans,
                                        fontSize = 12.sp,
                                        color = colors.muted,
                                    )
                                }
                                Text(
                                    text = row.totalText,
                                    fontFamily = PlusJakartaSans,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = colors.ink,
                                )
                            }
                        }
                    }
                }
            }
        }

        if (toast != null) {
            SavedToastBar(
                toast = toast,
                onMainClick = {},
                onUndoClick = onUndo,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(16.dp),
            )
        }
    }

    if (showFilterSheet) {
        FilterHistorySheet(
            initialPeriod = periodFilter,
            initialCustomFrom = customFrom,
            initialCustomTo = customTo,
            reportTitle = reportTitle,
            initialCategoryId = selectedCategoryId,
            thisCycle = thisCycle,
            lastCycle = lastCycle,
            today = today,
            onDismiss = { showFilterSheet = false },
            onApply = { nextPeriod, nextFrom, nextTo, nextCat ->
                onApplyFilters(nextPeriod, nextFrom, nextTo, nextCat)
                showFilterSheet = false
            },
        )
    }
    if (showExportSheet) {
        ExportSheet(
            initialFilter = remember { exportFilter() },
            entryMonths = entryMonths,
            today = today,
            preview = exportPreview,
            export = exportExcel,
            onDismiss = { showExportSheet = false },
        )
    }
}

private val HistoryCardTopShape = RoundedCornerShape(
    topStart = SisaRadii.Card,
    topEnd = SisaRadii.Card,
)
private val HistoryCardBottomShape = RoundedCornerShape(
    bottomStart = SisaRadii.Card,
    bottomEnd = SisaRadii.Card,
)
private val HistoryCardMiddleShape = RoundedCornerShape(0.dp)
private val HistoryCardSingleShape = RoundedCornerShape(SisaRadii.Card)

private sealed interface HistoryDayListItem {
    val key: String
    val contentType: String

    data class Header(
        override val key: String,
        val label: String,
        val totalText: String,
    ) : HistoryDayListItem {
        override val contentType: String = "day_header"
    }

    data class EntryItem(
        override val key: String,
        val entry: Entry,
        val subtitle: String,
        val amountText: String,
        val isLast: Boolean,
    ) : HistoryDayListItem {
        override val contentType: String = "day_entry"
    }

    data class SpacerGap(override val key: String) : HistoryDayListItem {
        override val contentType: String = "day_gap"
    }
}

private data class HistoryNameRowItem(
    val item: HistoryNameGroup,
    val countText: String,
    val totalText: String,
    val isFirst: Boolean,
    val isLast: Boolean,
)

private fun buildHistoryDayItems(groups: List<HistoryDayGroup>): List<HistoryDayListItem> {
    if (groups.isEmpty()) return emptyList()
    val out = ArrayList<HistoryDayListItem>(groups.size * 4)
    groups.forEachIndexed { gIdx, group ->
        out.add(
            HistoryDayListItem.Header(
                key = "h_${group.date}",
                label = group.label,
                totalText = formatRupiahFast(group.total),
            ),
        )
        group.entries.forEachIndexed { eIdx, entry ->
            val baseSub = entry.categoryId?.let { SisaCategories.look(it).label } ?: "No category"
            val sub = when {
                entry.isEstimate -> "Estimate · Not counted"
                entry.excludedFromStats -> "$baseSub · Excluded"
                entry.source == "recurring" -> "$baseSub · Fixed bill"
                else -> baseSub
            }
            out.add(
                HistoryDayListItem.EntryItem(
                    key = entry.id,
                    entry = entry,
                    subtitle = sub,
                    amountText = formatRupiahFast(entry.amount),
                    isLast = eIdx == group.entries.lastIndex,
                ),
            )
        }
        if (gIdx < groups.lastIndex) {
            out.add(HistoryDayListItem.SpacerGap(key = "g_${group.date}"))
        }
    }
    return out
}

private fun buildHistoryNameItems(groups: List<HistoryNameGroup>): List<HistoryNameRowItem> =
    groups.mapIndexed { idx, item ->
        HistoryNameRowItem(
            item = item,
            countText = if (item.count == 1) "1 time" else "${item.count} times",
            totalText = formatRupiahFast(item.total),
            isFirst = idx == 0,
            isLast = idx == groups.lastIndex,
        )
    }

private val ShortDateFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("d MMM")

private fun formatShortDateRange(start: LocalDate, end: LocalDate): String =
    if (start == end) start.format(ShortDateFormatter)
    else "${start.format(ShortDateFormatter)} – ${end.format(ShortDateFormatter)}"

private fun formatIsoRange(fromIso: String?, toIso: String?): String? {
    val start = fromIso?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return null
    val end = toIso?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: start
    return formatShortDateRange(start, end)
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
private fun FilterHistorySheet(
    initialPeriod: HistoryPeriodFilter,
    initialCustomFrom: String?,
    initialCustomTo: String?,
    reportTitle: String?,
    initialCategoryId: String?,
    thisCycle: Pair<LocalDate, LocalDate>,
    lastCycle: Pair<LocalDate, LocalDate>,
    today: LocalDate,
    onDismiss: () -> Unit,
    onApply: (HistoryPeriodFilter, String?, String?, String?) -> Unit,
) {
    val colors = SisaThemeTokens.colors

    var draftPeriod by remember { mutableStateOf(initialPeriod) }
    var draftCustomFrom by remember { mutableStateOf(initialCustomFrom) }
    var draftCustomTo by remember { mutableStateOf(initialCustomTo) }
    var draftCategoryId by remember { mutableStateOf(initialCategoryId) }
    var showDateRangeDialog by remember { mutableStateOf(false) }

    val customRangeLabel = if (draftPeriod == HistoryPeriodFilter.REPORT && reportTitle != null) {
        reportTitle
    } else {
        formatIsoRange(draftCustomFrom, draftCustomTo) ?: "Custom range"
    }
    val hasDraftFilter = draftPeriod != HistoryPeriodFilter.ALL_TIME || draftCategoryId != null

    SisaSheet(onDismiss = onDismiss) {
        Column(
            verticalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
        ) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = "Filter history",
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp,
                    color = colors.ink,
                )
                Text(
                    text = "Cancel",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 14.sp,
                    color = colors.barOk,
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button, onClick = onDismiss)
                        .padding(horizontal = 8.dp, vertical = 14.dp),
                )
            }

            // Date range section
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Date range",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                    color = colors.muted,
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    HistoryFilterChip(
                        label = "All time",
                        selected = draftPeriod == HistoryPeriodFilter.ALL_TIME,
                        onClick = { draftPeriod = HistoryPeriodFilter.ALL_TIME },
                    )
                    HistoryFilterChip(
                        label = "This cycle",
                        selected = draftPeriod == HistoryPeriodFilter.THIS_CYCLE,
                        onClick = { draftPeriod = HistoryPeriodFilter.THIS_CYCLE },
                    )
                    HistoryFilterChip(
                        label = "Last cycle",
                        selected = draftPeriod == HistoryPeriodFilter.LAST_CYCLE,
                        onClick = { draftPeriod = HistoryPeriodFilter.LAST_CYCLE },
                    )
                    HistoryFilterChip(
                        label = customRangeLabel,
                        leadingIconPath = SisaGlyphs.ViewByDay,
                        selected = draftPeriod == HistoryPeriodFilter.CUSTOM || draftPeriod == HistoryPeriodFilter.REPORT,
                        onClick = { showDateRangeDialog = true },
                    )
                }
                val cycleHint = when (draftPeriod) {
                    HistoryPeriodFilter.THIS_CYCLE -> formatShortDateRange(thisCycle.first, thisCycle.second)
                    HistoryPeriodFilter.LAST_CYCLE -> formatShortDateRange(lastCycle.first, lastCycle.second)
                    HistoryPeriodFilter.CUSTOM -> formatIsoRange(draftCustomFrom, draftCustomTo)
                    HistoryPeriodFilter.ALL_TIME, HistoryPeriodFilter.REPORT -> null
                }
                if (cycleHint != null) {
                    Text(
                        text = cycleHint,
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Medium,
                        fontSize = 12.sp,
                        color = colors.muted,
                    )
                }
            }

            // Category section
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Category",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                    color = colors.muted,
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    CategoryPill(
                        label = "All categories",
                        selected = draftCategoryId == null,
                        onClick = { draftCategoryId = null },
                    )
                    (SisaCategories.all + SisaCategories.Uncategorized).forEach { cat ->
                        CategoryPill(
                            label = cat.label,
                            selected = draftCategoryId == cat.code,
                            onClick = { draftCategoryId = cat.code },
                        )
                    }
                }
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .height(56.dp)
                        .clip(RoundedCornerShape(SisaRadii.Button))
                        .clickable(enabled = hasDraftFilter, role = Role.Button) {
                            draftPeriod = HistoryPeriodFilter.ALL_TIME
                            draftCustomFrom = null
                            draftCustomTo = null
                            draftCategoryId = null
                        }
                        .padding(horizontal = 20.dp),
                ) {
                    Text(
                        text = "Reset",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 15.sp,
                        color = if (hasDraftFilter) colors.over else colors.muted,
                    )
                }
                Button(
                    onClick = {
                        onApply(draftPeriod, draftCustomFrom, draftCustomTo, draftCategoryId)
                    },
                    shape = RoundedCornerShape(SisaRadii.Button),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colors.primary,
                        contentColor = colors.onPrimary,
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .height(56.dp),
                ) {
                    Text(
                        text = "Apply",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 15.sp,
                    )
                }
            }
        }
    }

    if (showDateRangeDialog) {
        SisaDateRangePickerDialog(
            initialStartIso = draftCustomFrom,
            initialEndIso = draftCustomTo,
            today = today,
            onDismiss = { showDateRangeDialog = false },
            onConfirm = { start, end ->
                draftPeriod = HistoryPeriodFilter.CUSTOM
                draftCustomFrom = start.toString()
                draftCustomTo = end.toString()
                showDateRangeDialog = false
            },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SisaDateRangePickerDialog(
    initialStartIso: String?,
    initialEndIso: String?,
    today: LocalDate,
    onDismiss: () -> Unit,
    onConfirm: (LocalDate, LocalDate) -> Unit,
) {
    val colors = SisaThemeTokens.colors
    // Anchor all millis conversions strictly to UTC midnight to prevent timezone shifts (including 00:00–07:00 WIB).
    val maxUtcMillis = remember(today) {
        today.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    }
    val initialStartMillis = remember(initialStartIso) {
        initialStartIso?.let { iso ->
            runCatching { LocalDate.parse(iso).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli() }.getOrNull()
        }
    }
    val initialEndMillis = remember(initialEndIso) {
        initialEndIso?.let { iso ->
            runCatching { LocalDate.parse(iso).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli() }.getOrNull()
        }
    }
    val selectableDates = remember(maxUtcMillis, today.year) {
        object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long): Boolean = utcTimeMillis <= maxUtcMillis
            override fun isSelectableYear(year: Int): Boolean = year <= today.year
        }
    }
    val pickerState = rememberDateRangePickerState(
        initialSelectedStartDateMillis = initialStartMillis,
        initialSelectedEndDateMillis = initialEndMillis,
        selectableDates = selectableDates,
    )
    val pickerColors = DatePickerDefaults.colors(
        containerColor = colors.card,
        titleContentColor = colors.muted,
        headlineContentColor = colors.ink,
        weekdayContentColor = colors.muted,
        subheadContentColor = colors.muted,
        navigationContentColor = colors.ink,
        yearContentColor = colors.ink,
        currentYearContentColor = colors.primary,
        selectedYearContentColor = colors.onPrimary,
        selectedYearContainerColor = colors.primary,
        dayContentColor = colors.ink,
        disabledDayContentColor = colors.muted.copy(alpha = 0.4f),
        selectedDayContentColor = colors.onPrimary,
        disabledSelectedDayContentColor = colors.muted,
        selectedDayContainerColor = colors.primary,
        disabledSelectedDayContainerColor = colors.line,
        todayContentColor = colors.barOk,
        todayDateBorderColor = colors.barOk,
        dayInSelectionRangeContainerColor = colors.tankOk,
        dayInSelectionRangeContentColor = colors.textOk,
        dividerColor = colors.line,
    )

    DatePickerDialog(
        onDismissRequest = onDismiss,
        colors = pickerColors,
        shape = RoundedCornerShape(SisaRadii.Sheet),
        confirmButton = {
            TextButton(
                enabled = pickerState.selectedStartDateMillis != null,
                onClick = {
                    val startMs = pickerState.selectedStartDateMillis ?: return@TextButton
                    val endMs = pickerState.selectedEndDateMillis ?: startMs
                    val start = Instant.ofEpochMilli(startMs).atZone(ZoneOffset.UTC).toLocalDate()
                    val end = Instant.ofEpochMilli(endMs).atZone(ZoneOffset.UTC).toLocalDate()
                    onConfirm(start, end)
                },
            ) {
                Text(
                    text = "Done",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    color = if (pickerState.selectedStartDateMillis != null) colors.primary else colors.muted,
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(
                    text = "Cancel",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.muted,
                )
            }
        },
    ) {
        val selectedStart = pickerState.selectedStartDateMillis?.let {
            Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()
        }
        val selectedEnd = pickerState.selectedEndDateMillis?.let {
            Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()
        }
        DateRangePicker(
            state = pickerState,
            colors = pickerColors,
            showModeToggle = true,
            title = {
                Text(
                    text = "Select date range",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    color = colors.muted,
                    modifier = Modifier.padding(start = 24.dp, top = 20.dp, end = 24.dp),
                )
            },
            headline = {
                val headlineText = when {
                    selectedStart != null && selectedEnd != null -> formatShortDateRange(selectedStart, selectedEnd)
                    selectedStart != null -> "${selectedStart.format(ShortDateFormatter)} – End"
                    else -> "Start – End"
                }
                Text(
                    text = headlineText,
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.Bold,
                    fontSize = 24.sp,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(start = 24.dp, end = 24.dp, bottom = 12.dp),
                )
            },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
internal fun HistoryFilterChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    leadingIconPath: String? = null,
) {
    val colors = SisaThemeTokens.colors
    val fg = if (selected) colors.onPrimary else colors.ink
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(SisaRadii.Chip))
            .background(if (selected) colors.primary else colors.paper)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp),
    ) {
        if (leadingIconPath != null) {
            Icon(
                imageVector = strokeVector(leadingIconPath, 2f),
                contentDescription = null,
                tint = fg,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 13.sp,
            color = fg,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun HistoryEmptyState(
    filtered: Boolean,
    onReset: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 28.dp),
    ) {
        Text(
            text = if (filtered) "No expenses match these filters" else "No expenses yet",
            fontFamily = PlusJakartaSans,
            fontSize = 15.sp,
            color = colors.muted,
            textAlign = TextAlign.Center,
        )
        if (filtered) {
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(SisaRadii.Chip))
                    .clickable(role = Role.Button, onClick = onReset)
                    .padding(horizontal = 16.dp),
            ) {
                Text(
                    text = "Reset filters",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 14.sp,
                    color = colors.barOk,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun EditEntrySheet(
    entry: Entry,
    todayIso: String,
    onDismiss: () -> Unit,
    onSave: (name: String, amount: Long, categoryId: String?, spentOn: String) -> Unit,
    onDelete: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val context = LocalContext.current

    var amountDigits by remember(entry.id) { mutableStateOf(entry.amount.toString()) }
    var name by remember(entry.id) { mutableStateOf(entry.name) }
    var categoryId by remember(entry.id) { mutableStateOf(entry.categoryId) }
    var spentOn by remember(entry.id) { mutableStateOf(entry.spentOn) }

    val today = remember(todayIso) { LocalDate.parse(todayIso) }
    val recentDates = remember(today) {
        (0..3).map { today.minusDays(it.toLong()) }
    }

    SisaSheet(onDismiss = onDismiss) {
        Column(
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .imePadding()
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = "Edit expense",
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp,
                    color = colors.ink,
                )
                Text(
                    text = "Cancel",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 14.sp,
                    color = colors.barOk,
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button, onClick = onDismiss)
                        .padding(horizontal = 8.dp, vertical = 14.dp),
                )
            }

            // Amount input (72dp, 36sp ExtraBold)
            BasicTextField(
                value = amountDigits,
                onValueChange = { raw ->
                    amountDigits = amountDigits(raw)
                },
                singleLine = true,
                visualTransformation = ThousandsSeparators,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                textStyle = TextStyle(
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = 36.sp,
                    color = colors.ink,
                ),
                cursorBrush = SolidColor(colors.barOk),
                decorationBox = { inner ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(72.dp)
                            .clip(RoundedCornerShape(SisaRadii.Chip))
                            .background(colors.paper)
                            .padding(horizontal = 16.dp),
                    ) {
                        Text(
                            text = "Rp",
                            fontFamily = BricolageGrotesque,
                            fontWeight = FontWeight.ExtraBold,
                            fontSize = 28.sp,
                            color = colors.muted,
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Box(modifier = Modifier.weight(1f)) { inner() }
                    }
                },
            )

            // Name input (52dp)
            BasicTextField(
                value = name,
                onValueChange = { name = it },
                singleLine = true,
                textStyle = TextStyle(
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Medium,
                    fontSize = 16.sp,
                    color = colors.ink,
                ),
                cursorBrush = SolidColor(colors.barOk),
                decorationBox = { inner ->
                    Box(
                        contentAlignment = Alignment.CenterStart,
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(52.dp)
                            .clip(RoundedCornerShape(SisaRadii.Chip))
                            .background(colors.paper)
                            .padding(horizontal = 16.dp),
                    ) {
                        inner()
                    }
                },
            )

            // Category pills
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SisaCategories.all.forEach { cat ->
                    CategoryPill(
                        label = cat.label,
                        selected = categoryId == cat.code,
                        onClick = { categoryId = cat.code },
                    )
                }
            }

            // Date pills + custom date picker
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                recentDates.forEachIndexed { idx, d ->
                    val iso = d.toString()
                    val label = when (idx) {
                        0 -> "Today"
                        1 -> "Yesterday"
                        else -> d.format(SisaDateFormats.dayLabelFormatter)
                    }
                    val selected = spentOn == iso
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .heightIn(min = 48.dp)
                            .clip(RoundedCornerShape(SisaRadii.Pill))
                            .background(if (selected) colors.primary else colors.paper)
                            .clickable(role = Role.RadioButton) { spentOn = iso }
                            .padding(horizontal = 14.dp),
                    ) {
                        Text(
                            text = label,
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 13.sp,
                            color = if (selected) colors.onPrimary else colors.ink,
                        )
                    }
                }
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(SisaRadii.Pill))
                        .background(colors.paper)
                        .clickable(role = Role.Button) {
                            val current = runCatching { LocalDate.parse(spentOn) }.getOrDefault(today)
                            DatePickerDialog(
                                context,
                                { _, y, m, d ->
                                    spentOn = LocalDate.of(y, m + 1, d).toString()
                                },
                                current.year,
                                current.monthValue - 1,
                                current.dayOfMonth,
                            ).show()
                        }
                        .padding(horizontal = 14.dp),
                ) {
                    Text(
                        text = if (recentDates.any { it.toString() == spentOn }) "Other date" else spentOn,
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 13.sp,
                        color = colors.ink,
                    )
                }
            }

            if (entry.source == "recurring") {
                Text(
                    text = "Fixed bill — edit or pause it in Settings.",
                    fontFamily = PlusJakartaSans,
                    fontSize = 13.sp,
                    color = colors.muted,
                )
            }

            Spacer(modifier = Modifier.height(4.dp))

            Row(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                if (entry.source != "recurring") {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .height(56.dp)
                            .clip(RoundedCornerShape(SisaRadii.Button))
                            .clickable(role = Role.Button, onClick = onDelete)
                            .padding(horizontal = 20.dp),
                    ) {
                        Text(
                            text = "Delete",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 15.sp,
                            color = colors.over,
                        )
                    }
                }
                val parsedAmount = amountDigits.toLongOrNull() ?: 0L
                Button(
                    onClick = { onSave(name.trim(), parsedAmount, categoryId, spentOn) },
                    enabled = parsedAmount > 0L && entry.source != "recurring",
                    shape = RoundedCornerShape(SisaRadii.Button),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colors.primary,
                        contentColor = colors.onPrimary,
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .height(56.dp),
                ) {
                    Text(
                        text = "Save",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 15.sp,
                    )
                }
            }
        }
    }
}
