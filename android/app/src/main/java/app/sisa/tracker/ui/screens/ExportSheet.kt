package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.CategoryPill
import app.sisa.tracker.ui.components.SisaSheet
import app.sisa.tracker.ui.components.SisaSwitch
import app.sisa.tracker.ui.components.ThousandsSeparators
import app.sisa.tracker.ui.components.amountDigits
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaCategories
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.formatRupiahFast
import app.sisa.tracker.ui.theme.strokeVector
import java.time.LocalDate
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.sisa_core.EntryFilter
import uniffi.sisa_core.ExportPreview
import uniffi.sisa_core.ExportSheets

private enum class ExportOption { CATEGORIES, NAME, AMOUNT, INCLUDE, SHEETS }

/**
 * Excel export options. Each row shows its current value and opens one at a time, so the sheet
 * stays short. It starts from what History shows.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ExportSheet(
    initialFilter: EntryFilter,
    entryMonths: List<String>,
    today: LocalDate,
    preview: suspend (EntryFilter) -> ExportPreview,
    export: suspend (EntryFilter, ExportSheets, String) -> Boolean,
    onDismiss: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val scope = rememberCoroutineScope()
    var filter by remember { mutableStateOf(initialFilter) }
    var sheets by remember { mutableStateOf(ExportSheets(byCategory = true, byMonth = true, byName = false)) }
    var open by remember { mutableStateOf<ExportOption?>(null) }
    var pickingPeriod by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf<ExportPreview?>(null) }
    var exporting by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }

    LaunchedEffect(filter) {
        delay(120L)
        val result = runCatching { preview(filter) }
        found = result.getOrNull()
        failed = result.isFailure
    }
    val toggle: (ExportOption) -> Unit = { open = if (open == it) null else it }

    SisaSheet(onDismiss = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .imePadding()
                .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
        ) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = "Export to Excel",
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

            OptionRow("Period", found?.title.orEmpty(), expanded = null, onClick = { pickingPeriod = true })

            OptionRow("Categories", categoriesValue(filter.categoryIds), open == ExportOption.CATEGORIES, {
                toggle(ExportOption.CATEGORIES)
            }) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    CategoryPill(
                        label = "All categories",
                        selected = filter.categoryIds.isEmpty(),
                        onClick = { filter = filter.copy(categoryIds = emptyList()) },
                    )
                    (SisaCategories.all + SisaCategories.Uncategorized).forEach { cat ->
                        val selected = cat.code in filter.categoryIds
                        CategoryPill(
                            label = cat.label,
                            selected = selected,
                            onClick = {
                                val ids = if (selected) filter.categoryIds - cat.code else filter.categoryIds + cat.code
                                filter = filter.copy(categoryIds = ids)
                            },
                        )
                    }
                }
            }

            OptionRow("Name", filter.query.trim().ifEmpty { "Any" }, open == ExportOption.NAME, {
                toggle(ExportOption.NAME)
            }) {
                ExportInput(
                    value = filter.query,
                    placeholder = "Name contains",
                    onChange = { filter = filter.copy(query = it) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            OptionRow("Amount", amountValue(filter.minAmount, filter.maxAmount), open == ExportOption.AMOUNT, {
                toggle(ExportOption.AMOUNT)
            }) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ExportInput(
                        value = filter.minAmount?.toString().orEmpty(),
                        placeholder = "From Rp",
                        onChange = { filter = filter.copy(minAmount = amountDigits(it).toLongOrNull()) },
                        amount = true,
                        modifier = Modifier.weight(1f),
                    )
                    ExportInput(
                        value = filter.maxAmount?.toString().orEmpty(),
                        placeholder = "To Rp",
                        onChange = { filter = filter.copy(maxAmount = amountDigits(it).toLongOrNull()) },
                        amount = true,
                        modifier = Modifier.weight(1f),
                    )
                }
            }

            OptionRow("Include", includeValue(filter), open == ExportOption.INCLUDE, {
                toggle(ExportOption.INCLUDE)
            }) {
                IncludeSwitch("Fixed bills", !filter.skipFixedBills) {
                    filter = filter.copy(skipFixedBills = !it)
                }
                IncludeSwitch("Transfers and estimates", !filter.skipUncounted) {
                    filter = filter.copy(skipUncounted = !it)
                }
            }

            OptionRow("Extra sheets", sheetsValue(sheets), open == ExportOption.SHEETS, {
                toggle(ExportOption.SHEETS)
            }) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    HistoryFilterChip("By category", sheets.byCategory, { sheets = sheets.copy(byCategory = !sheets.byCategory) })
                    HistoryFilterChip("By month", sheets.byMonth, { sheets = sheets.copy(byMonth = !sheets.byMonth) })
                    HistoryFilterChip("By name", sheets.byName, { sheets = sheets.copy(byName = !sheets.byName) })
                }
            }

            val count = found?.entryCount ?: 0L
            Text(
                text = when {
                    failed -> "The file could not be created. Try again."
                    found == null -> ""
                    count == 0L -> "Nothing matches these options"
                    else -> "$count ${if (count == 1L) "entry" else "entries"}, " +
                        "${formatRupiahFast(found?.totalSpent ?: 0L)} spent"
                },
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Medium,
                fontSize = 14.sp,
                color = if (failed) colors.over else colors.muted,
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 16.dp, bottom = 12.dp),
            )
            Button(
                onClick = {
                    exporting = true
                    failed = false
                    scope.launch {
                        val title = runCatching { preview(filter).title }.getOrNull()
                        val done = title != null && export(filter, sheets, title)
                        exporting = false
                        if (done) onDismiss() else failed = true
                    }
                },
                enabled = count > 0L && !exporting,
                shape = RoundedCornerShape(SisaRadii.Button),
                colors = ButtonDefaults.buttonColors(
                    containerColor = colors.primary,
                    contentColor = colors.onPrimary,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp),
            ) {
                Text(
                    text = if (exporting) "Creating file…" else "Export",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                )
            }
        }
    }

    if (pickingPeriod) {
        PeriodSheet(
            initial = filter.period,
            entryMonths = entryMonths,
            today = today,
            confirmVerb = "Use",
            offerAllTime = true,
            onDismiss = { pickingPeriod = false },
            onPick = {
                filter = filter.copy(period = it)
                pickingPeriod = false
            },
        )
    }
}

private fun categoriesValue(ids: List<String>): String = when (ids.size) {
    0 -> "All"
    1, 2 -> ids.joinToString(", ") { SisaCategories.look(it).label }
    else -> "${ids.size} categories"
}

private fun amountValue(min: Long?, max: Long?): String = when {
    min == null && max == null -> "Any"
    max == null -> "${formatRupiahFast(min ?: 0L)} or more"
    min == null -> "${formatRupiahFast(max)} or less"
    else -> "${formatRupiahFast(min)} – ${formatRupiahFast(max)}"
}

private fun includeValue(filter: EntryFilter): String = when {
    filter.skipFixedBills && filter.skipUncounted -> "Daily spending only"
    filter.skipFixedBills -> "No fixed bills"
    filter.skipUncounted -> "Only what counts"
    else -> "Everything"
}

private fun sheetsValue(sheets: ExportSheets): String = listOfNotNull(
    "Category".takeIf { sheets.byCategory },
    "Month".takeIf { sheets.byMonth },
    "Name".takeIf { sheets.byName },
).joinToString(", ").ifEmpty { "None" }

/** `expanded` is null when the row opens another sheet instead of unfolding. */
@Composable
private fun OptionRow(
    label: String,
    value: String,
    expanded: Boolean?,
    onClick: () -> Unit,
    content: @Composable ColumnScope.() -> Unit = {},
) {
    val colors = SisaThemeTokens.colors
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics {
                if (expanded != null) stateDescription = if (expanded) "Open" else "Closed"
            },
    ) {
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 15.sp,
            color = colors.ink,
        )
        Text(
            text = value,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Medium,
            fontSize = 14.sp,
            color = colors.muted,
            textAlign = TextAlign.End,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Icon(
            imageVector = strokeVector(if (expanded == true) SisaGlyphs.ChevronDown else SisaGlyphs.Chevron),
            contentDescription = null,
            tint = colors.muted,
            modifier = Modifier.size(18.dp),
        )
    }
    if (expanded == true) {
        Column(modifier = Modifier.padding(bottom = 12.dp), content = content)
    }
}

@Composable
private fun IncludeSwitch(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontSize = 14.sp,
            color = SisaThemeTokens.colors.ink,
            modifier = Modifier.weight(1f),
        )
        SisaSwitch(checked = checked, onCheckedChange = onChange, label = label)
    }
}

@Composable
private fun ExportInput(
    value: String,
    placeholder: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    amount: Boolean = false,
) {
    val colors = SisaThemeTokens.colors
    BasicTextField(
        value = value,
        onValueChange = onChange,
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = if (amount) KeyboardType.Number else KeyboardType.Text),
        visualTransformation = if (amount) ThousandsSeparators else VisualTransformation.None,
        textStyle = TextStyle(
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Medium,
            fontSize = 15.sp,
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
                if (value.isEmpty()) {
                    Text(text = placeholder, fontFamily = PlusJakartaSans, fontSize = 15.sp, color = colors.muted)
                }
                inner()
            }
        },
        modifier = modifier,
    )
}
