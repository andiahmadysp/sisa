package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.components.SegmentedToggle
import app.sisa.tracker.ui.components.SisaSwitch
import app.sisa.tracker.ui.components.ThousandsSeparators
import app.sisa.tracker.ui.components.amountDigits
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.voice.VoiceModelStatus
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import uniffi.sisa_core.BudgetSnapshot
import uniffi.sisa_core.RecurringRule
import uniffi.sisa_core.UserSettings
import uniffi.sisa_core.formatRupiah

@Composable
fun SettingsScreen(
    settings: UserSettings,
    budget: BudgetSnapshot,
    recurringRules: List<RecurringRule>,
    askBeforeSavingVoice: Boolean,
    voiceModelStatus: VoiceModelStatus,
    pendingSyncCount: Long,
    syncStatusMessage: String?,
    updateStatusMessage: String?,
    updateAvailable: Boolean,
    offlineMode: Boolean,
    onBack: () -> Unit,
    onUpdateBudget: (monthlyCap: Long?, bufferPercent: Int, startDay: Int) -> Unit,
    onSaveRecurringRule: (id: String?, name: String, amount: Long, dayOfMonth: Int, isActive: Boolean) -> Unit,
    onDeleteRecurringRule: (id: String) -> Unit,
    onToggleAskBeforeSaving: (Boolean) -> Unit,
    onDownloadVoiceModel: () -> Unit,
    onSyncNow: () -> Unit,
    onExportCsv: () -> Unit,
    onCheckUpdates: () -> Unit,
    onSignOut: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    var capText by remember {
        mutableStateOf(settings.monthlyBudget?.toString().orEmpty())
    }
    var capFieldFocused by remember { mutableStateOf(false) }
    LaunchedEffect(settings.monthlyBudget) {
        if (!capFieldFocused) {
            capText = settings.monthlyBudget?.toString().orEmpty()
        }
    }
    var showStartDayDialog by remember { mutableStateOf(false) }
    var editingRule by remember { mutableStateOf<RecurringRule?>(null) }
    var showAddRuleDialog by remember { mutableStateOf(false) }
    var showSignOutConfirm by remember { mutableStateOf(false) }
    var signingOut by remember { mutableStateOf(false) }

    val commitCap: () -> Unit = {
        val parsed = capText.toLongOrNull()?.takeIf { it > 0L }
        if (!signingOut && parsed != null && parsed != settings.monthlyBudget) {
            onUpdateBudget(parsed, settings.bufferPercent, settings.periodStartDay)
        }
    }
    val latestCommitCap by rememberUpdatedState(commitCap)
    DisposableEffect(Unit) {
        onDispose { latestCommitCap() }
    }
    val effectiveCap: () -> Long? = {
        capText.toLongOrNull()?.takeIf { it > 0L } ?: settings.monthlyBudget
    }

    val bufferOptions = listOf(0, 10, 20)
    val selectedBufferIndex = bufferOptionIndex(settings.bufferPercent)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding()
            .imePadding(),
    ) {
        ScreenTopBar(
            title = "Settings",
            onBack = {
                commitCap()
                onBack()
            },
        )

        Column(
            verticalArrangement = Arrangement.spacedBy(SisaSpacing.CardGap),
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = SisaSpacing.ScreenMargin, vertical = 12.dp),
        ) {
            // Card 1: Cap, buffer, month start day
            SettingsCard {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Monthly cap",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = when {
                                budget.fixedBillsExceedCap -> "Fixed bills are higher than your cap"
                                budget.hasCap -> "Today's limit: ${formatRupiah(budget.dailyLimit)}"
                                else -> "Set a monthly cap"
                            },
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = if (budget.fixedBillsExceedCap) colors.over else colors.muted,
                        )
                    }
                    BasicTextField(
                        value = capText,
                        onValueChange = { raw ->
                            capText = amountDigits(raw)
                        },
                        singleLine = true,
                        visualTransformation = ThousandsSeparators,
                        keyboardOptions = KeyboardOptions(
                            keyboardType = KeyboardType.Number,
                            imeAction = ImeAction.Done,
                        ),
                        keyboardActions = KeyboardActions(onDone = { commitCap() }),
                        textStyle = TextStyle(
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            textAlign = TextAlign.End,
                            color = colors.ink,
                        ),
                        cursorBrush = SolidColor(colors.barOk),
                        decorationBox = { inner ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.End,
                                modifier = Modifier
                                    .width(132.dp)
                                    .height(48.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Pill))
                                    .background(colors.paper)
                                    .padding(horizontal = 12.dp),
                            ) {
                                Text(
                                    text = "Rp",
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 13.sp,
                                    color = colors.muted,
                                )
                                Box(modifier = Modifier.weight(1f)) { inner() }
                            }
                        },
                        modifier = Modifier.onFocusChanged { focus ->
                            capFieldFocused = focus.isFocused
                            if (!focus.isFocused) {
                                val parsed = capText.toLongOrNull()?.takeIf { it > 0L }
                                if (parsed == null) {
                                    capText = settings.monthlyBudget?.toString().orEmpty()
                                } else {
                                    commitCap()
                                }
                            }
                        },
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Buffer",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = "Kept aside for surprises",
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = colors.muted,
                        )
                    }
                    SegmentedToggle(
                        options = listOf("0%", "10%", "20%"),
                        selectedIndex = selectedBufferIndex,
                        onSelect = { idx ->
                            onUpdateBudget(effectiveCap(), bufferOptions[idx], settings.periodStartDay)
                        },
                        modifier = Modifier.width(168.dp),
                    )
                }

                val cycleRange = remember(settings.periodStartDay, budget.today) {
                    formatCyclePreview(settings.periodStartDay, budget.today)
                }
                val cycleLabel = when (settings.periodStartDay) {
                    1 -> "1st"
                    31 -> "Last day"
                    else -> "Day ${settings.periodStartDay}"
                }
                val cycleSub = when (settings.periodStartDay) {
                    1 -> "Calendar month · ${cycleRange.range}"
                    31 -> "Ends on the ${ordinalDay(cycleRange.endDay)} · Adjusts in short months"
                    else -> "Starts on payday (${ordinalDay(settings.periodStartDay)}) · ${cycleRange.range}"
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .clickable(role = Role.Button) { showStartDayDialog = true },
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                        Text(
                            text = "Budget cycle",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = cycleSub,
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = colors.muted,
                        )
                    }
                    Text(
                        text = cycleLabel,
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                        color = colors.ink,
                    )
                }
            }

            // Card 2: Fixed bills
            SettingsCard {
                val activeFixedTotal = remember(recurringRules) {
                    recurringRules.filter { it.isActive }.sumOf { it.amount }
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Fixed bills",
                            fontFamily = BricolageGrotesque,
                            fontWeight = FontWeight.Bold,
                            fontSize = 18.sp,
                            color = colors.ink,
                        )
                        if (recurringRules.isNotEmpty()) {
                            Text(
                                text = if (activeFixedTotal > 0L) {
                                    "${formatRupiah(activeFixedTotal)}/mo · Deducted from your cap"
                                } else {
                                    "All bills paused"
                                },
                                fontFamily = PlusJakartaSans,
                                fontSize = 12.sp,
                                color = colors.muted,
                            )
                        }
                    }
                    Text(
                        text = "Add bill",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 13.sp,
                        color = colors.barOk,
                        modifier = Modifier
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button) { showAddRuleDialog = true }
                            .padding(horizontal = 8.dp, vertical = 14.dp),
                    )
                }

                if (recurringRules.isEmpty()) {
                    Text(
                        text = "No fixed bills yet",
                        fontFamily = PlusJakartaSans,
                        fontSize = 13.sp,
                        color = colors.muted,
                        modifier = Modifier.padding(vertical = 8.dp),
                    )
                } else {
                    recurringRules.forEach { rule ->
                        val ruleStatus = remember(rule, settings.periodStartDay, budget.today) {
                            formatFixedBillStatus(rule, settings.periodStartDay, budget.today)
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 56.dp)
                                .clickable(role = Role.Button) { editingRule = rule },
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = rule.name,
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 14.sp,
                                    color = if (rule.isActive) colors.ink else colors.muted,
                                )
                                Text(
                                    text = ruleStatus,
                                    fontFamily = PlusJakartaSans,
                                    fontSize = 12.sp,
                                    color = colors.muted,
                                )
                            }
                            Text(
                                text = formatRupiah(rule.amount),
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.Bold,
                                fontSize = 14.sp,
                                color = if (rule.isActive) colors.ink else colors.muted,
                            )
                        }
                    }
                }
            }

            // Card 3: Voice, Quick Tap, Sync, Export, Updates
            SettingsCard {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Ask before saving voice",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = "Check the words first",
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = colors.muted,
                        )
                    }
                    SisaSwitch(
                        checked = askBeforeSavingVoice,
                        onCheckedChange = onToggleAskBeforeSaving,
                        label = "Ask before saving voice",
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Voice language",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = when (voiceModelStatus) {
                                VoiceModelStatus.INSTALLED -> "Works offline"
                                VoiceModelStatus.PENDING_DOWNLOAD -> "Downloading Indonesian voice…"
                                VoiceModelStatus.NEEDS_DOWNLOAD -> "Download required for offline voice"
                                VoiceModelStatus.UNSUPPORTED -> "On-device voice unavailable on this device"
                                VoiceModelStatus.UNKNOWN -> "Checks when you tap Speak"
                            },
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = colors.muted,
                        )
                    }
                    if (voiceModelStatus == VoiceModelStatus.NEEDS_DOWNLOAD) {
                        Text(
                            text = "Download",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                            color = colors.barOk,
                            modifier = Modifier
                                .heightIn(min = 48.dp)
                                .clickable(role = Role.Button, onClick = onDownloadVoiceModel)
                                .padding(horizontal = 8.dp, vertical = 14.dp),
                        )
                    } else {
                        Text(
                            text = "Indonesian",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                    }
                }

                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .padding(vertical = 8.dp),
                ) {
                    Text(
                        text = "Double tap to speak",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                        color = colors.ink,
                    )
                    Text(
                        text = "Settings > System > Gestures > Quick Tap > Use Quick Tap > Open app > gear icon > Sisa > Speak",
                        fontFamily = PlusJakartaSans,
                        fontSize = 12.sp,
                        lineHeight = 18.sp,
                        color = colors.muted,
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp),
                ) {
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp)
                            .clickable(enabled = !offlineMode, onClick = onSyncNow),
                    ) {
                        Text(
                            text = "Sync",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.sp,
                            color = colors.ink,
                        )
                        Text(
                            text = when {
                                offlineMode -> "Offline only on this phone"
                                syncStatusMessage != null -> syncStatusMessage
                                pendingSyncCount > 0L -> "Not synced yet ($pendingSyncCount)"
                                else -> "Up to date"
                            },
                            fontFamily = PlusJakartaSans,
                            fontSize = 12.sp,
                            color = colors.muted,
                        )
                    }
                    Text(
                        text = "Export CSV",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 13.sp,
                        color = colors.barOk,
                        modifier = Modifier
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button, onClick = onExportCsv)
                            .padding(horizontal = 8.dp, vertical = 14.dp),
                    )
                }

                if (!offlineMode) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button, onClick = onCheckUpdates),
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "App updates",
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.Bold,
                                fontSize = 14.sp,
                                color = colors.ink,
                            )
                            Text(
                                text = updateStatusMessage ?: "Version ${app.sisa.tracker.BuildConfig.VERSION_NAME}",
                                fontFamily = PlusJakartaSans,
                                fontSize = 12.sp,
                                color = colors.muted,
                            )
                        }
                        Text(
                            text = if (updateAvailable) "View" else "Check",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                            color = colors.barOk,
                        )
                    }
                }
            }

            // Sign out button
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(52.dp)
                    .clip(RoundedCornerShape(SisaRadii.Button))
                    .clickable(role = Role.Button) {
                        if (!offlineMode && pendingSyncCount > 0L) {
                            showSignOutConfirm = true
                        } else {
                            signingOut = true
                            onSignOut()
                        }
                    },
            ) {
                Text(
                    text = "Sign out",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                    color = colors.over,
                )
            }
            Spacer(modifier = Modifier.height(12.dp))
        }
    }

    if (showStartDayDialog) {
        var dayInput by remember { mutableStateOf(settings.periodStartDay.toString()) }
        val previewDay = (dayInput.toIntOrNull() ?: settings.periodStartDay).coerceIn(1, 31)
        val preview = remember(previewDay, budget.today) {
            formatCyclePreview(previewDay, budget.today)
        }
        val presets = listOf(1 to "1st", 25 to "25th", 28 to "28th", 31 to "Last day")
        @OptIn(ExperimentalLayoutApi::class)
        AlertDialog(
            onDismissRequest = { showStartDayDialog = false },
            containerColor = colors.card,
            title = { Text("Budget cycle", fontFamily = BricolageGrotesque, fontWeight = FontWeight.Bold) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        "Set this to your payday so each budget matches your income. Days 29–31 adjust automatically in shorter months.",
                        fontFamily = PlusJakartaSans,
                        fontSize = 13.sp,
                        color = colors.muted,
                    )
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        presets.forEach { (presetDay, presetLabel) ->
                            val selected = previewDay == presetDay
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .heightIn(min = 48.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Pill))
                                    .background(if (selected) colors.primary else colors.paper)
                                    .clickable(role = Role.RadioButton) {
                                        dayInput = presetDay.toString()
                                    }
                                    .padding(horizontal = 12.dp),
                            ) {
                                Text(
                                    text = presetLabel,
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 13.sp,
                                    color = if (selected) colors.onPrimary else colors.ink,
                                )
                            }
                        }
                    }
                    BasicTextField(
                        value = dayInput,
                        onValueChange = { dayInput = it.filter { c -> c.isDigit() }.take(2) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        textStyle = TextStyle(fontFamily = PlusJakartaSans, fontWeight = FontWeight.Bold, fontSize = 18.sp, color = colors.ink),
                        decorationBox = { inner ->
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(48.dp)
                                    .clip(RoundedCornerShape(SisaRadii.Pill))
                                    .background(colors.paper)
                                    .padding(horizontal = 14.dp),
                                contentAlignment = Alignment.CenterStart,
                            ) { inner() }
                        },
                    )
                    Text(
                        text = "Cycle: ${preview.range} (ends ${ordinalDay(preview.endDay)})",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 12.sp,
                        color = colors.barOk,
                    )
                }
            },
            confirmButton = {
                val parsedDay = dayInput.toIntOrNull()
                val validDay = parsedDay != null && parsedDay in 1..31
                TextButton(
                    enabled = validDay,
                    onClick = {
                        if (parsedDay != null && parsedDay in 1..31) {
                            onUpdateBudget(effectiveCap(), settings.bufferPercent, parsedDay)
                            showStartDayDialog = false
                        }
                    },
                ) {
                    Text(
                        "Save",
                        color = if (validDay) colors.primary else colors.muted,
                        fontWeight = FontWeight.Bold,
                    )
                }
            },
            dismissButton = {
                TextButton(onClick = { showStartDayDialog = false }) { Text("Cancel", color = colors.muted) }
            },
        )
    }

    if (showSignOutConfirm) {
        AlertDialog(
            onDismissRequest = { showSignOutConfirm = false },
            containerColor = colors.card,
            title = { Text("Unsynced changes", fontFamily = BricolageGrotesque, fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "You have $pendingSyncCount change(s) not synced yet. Signing out removes them from this phone.",
                    fontFamily = PlusJakartaSans,
                    fontSize = 14.sp,
                    color = colors.muted,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    showSignOutConfirm = false
                    signingOut = true
                    onSignOut()
                }) { Text("Sign out anyway", color = colors.over, fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                TextButton(onClick = { showSignOutConfirm = false }) { Text("Cancel", color = colors.muted) }
            },
        )
    }

    if (showAddRuleDialog || editingRule != null) {
        RecurringRuleDialog(
            existing = editingRule,
            existingRules = recurringRules,
            onDismiss = {
                showAddRuleDialog = false
                editingRule = null
            },
            onSave = { name, amount, dom, active ->
                onSaveRecurringRule(editingRule?.id, name, amount, dom, active)
                showAddRuleDialog = false
                editingRule = null
            },
            onDelete = editingRule?.let { rule ->
                {
                    onDeleteRecurringRule(rule.id)
                    editingRule = null
                }
            },
        )
    }
}

@Composable
private fun SettingsCard(content: @Composable () -> Unit) {
    val colors = SisaThemeTokens.colors
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(SisaRadii.Card))
            .background(colors.card)
            .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 12.dp),
    ) {
        content()
    }
}

@Composable
private fun RecurringRuleDialog(
    existing: RecurringRule?,
    existingRules: List<RecurringRule>,
    onDismiss: () -> Unit,
    onSave: (name: String, amount: Long, dayOfMonth: Int, isActive: Boolean) -> Unit,
    onDelete: (() -> Unit)?,
) {
    val colors = SisaThemeTokens.colors
    var name by remember { mutableStateOf(existing?.name.orEmpty()) }
    var amountText by remember { mutableStateOf(existing?.amount?.toString().orEmpty()) }
    var dayText by remember { mutableStateOf((existing?.dayOfMonth ?: 1).toString()) }
    var active by remember { mutableStateOf(existing?.isActive ?: true) }
    var submitting by remember { mutableStateOf(false) }

    val amt = amountText.toLongOrNull() ?: 0L
    val dom = dayText.toIntOrNull()
    val cleanName = name.trim()
    val isDuplicate = active && cleanName.isNotEmpty() && amt > 0L && dom != null && dom in 1..31 &&
        existingRules.any { other ->
            other.id != existing?.id &&
                other.isActive &&
                other.name.trim().equals(cleanName, ignoreCase = true) &&
                other.amount == amt &&
                other.dayOfMonth == dom
        }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = colors.card,
        title = {
            Text(
                if (existing == null) "Add fixed bill" else "Edit fixed bill",
                fontFamily = BricolageGrotesque,
                fontWeight = FontWeight.Bold,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                DialogInput("Name", name, { name = it }, KeyboardType.Text)
                DialogInput(
                    "Amount (Rp)",
                    amountText,
                    { amountText = amountDigits(it) },
                    KeyboardType.Number,
                    ThousandsSeparators,
                )
                DialogInput("Day of month (1-31)", dayText, { dayText = it.filter { c -> c.isDigit() }.take(2) }, KeyboardType.Number)
                Text(
                    text = "Charged once per cycle. Adjusts in shorter months.",
                    fontFamily = PlusJakartaSans,
                    fontSize = 12.sp,
                    color = colors.muted,
                )
                if (isDuplicate) {
                    Text(
                        text = "This fixed bill already exists.",
                        fontFamily = PlusJakartaSans,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = colors.over,
                    )
                }
                Row(
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("Active", fontFamily = PlusJakartaSans, fontWeight = FontWeight.SemiBold, color = colors.ink)
                    SisaSwitch(checked = active, onCheckedChange = { active = it }, label = "Bill active")
                }
            }
        },
        confirmButton = {
            val canSave = !submitting && !isDuplicate && cleanName.isNotEmpty() && amt > 0L && dom != null && dom in 1..31
            TextButton(
                enabled = canSave,
                onClick = {
                    if (canSave && dom != null) {
                        submitting = true
                        onSave(cleanName, amt, dom, active)
                    }
                },
            ) {
                Text(
                    "Save",
                    color = if (canSave) colors.primary else colors.muted,
                    fontWeight = FontWeight.Bold,
                )
            }
        },
        dismissButton = {
            Row {
                if (onDelete != null) {
                    TextButton(onClick = onDelete) { Text("Delete", color = colors.over) }
                }
                TextButton(onClick = onDismiss) { Text("Cancel", color = colors.muted) }
            }
        },
    )
}

@Composable
private fun DialogInput(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    type: KeyboardType,
    visualTransformation: VisualTransformation = VisualTransformation.None,
) {
    val colors = SisaThemeTokens.colors
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(label, fontFamily = PlusJakartaSans, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = colors.muted)
        BasicTextField(
            value = value,
            onValueChange = onChange,
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = type),
            visualTransformation = visualTransformation,
            textStyle = TextStyle(fontFamily = PlusJakartaSans, fontSize = 15.sp, color = colors.ink),
            decorationBox = { inner ->
                Box(
                    contentAlignment = Alignment.CenterStart,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp)
                        .clip(RoundedCornerShape(SisaRadii.Pill))
                        .background(colors.paper)
                        .padding(horizontal = 12.dp),
                ) { inner() }
            },
        )
    }
}

private data class CyclePreview(val range: String, val endDay: Int)

private val cycleShortFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("d MMM")

private fun formatCyclePreview(startDay: Int, todayIso: String): CyclePreview {
    val today = runCatching { LocalDate.parse(todayIso) }
        .getOrDefault(LocalDate.now(app.sisa.tracker.SisaDateFormats.jakartaZone))
    val (start, end) = app.sisa.tracker.sisaCycleBounds(today, startDay)
    return CyclePreview(
        range = "${start.format(cycleShortFormatter)} – ${end.format(cycleShortFormatter)}",
        endDay = end.dayOfMonth,
    )
}

internal fun recurringChargeDate(
    periodStart: LocalDate,
    periodEnd: LocalDate,
    periodStartDay: Int,
    dayOfMonth: Int,
): LocalDate {
    val startDom = periodStartDay.coerceIn(1, 31)
    val dom = dayOfMonth.coerceIn(1, 31)
    val target = if (dom >= startDom) {
        periodStart.withDayOfMonth(dom.coerceAtMost(periodStart.lengthOfMonth()))
    } else {
        val next = periodStart.withDayOfMonth(1).plusMonths(1)
        next.withDayOfMonth(dom.coerceAtMost(next.lengthOfMonth()))
    }
    return when {
        target.isBefore(periodStart) -> periodStart
        target.isAfter(periodEnd) -> periodEnd
        else -> target
    }
}

internal fun formatFixedBillStatus(
    rule: RecurringRule,
    periodStartDay: Int,
    todayIso: String,
): String {
    val every = "Every ${ordinalDay(rule.dayOfMonth)}"
    if (!rule.isActive) return "Paused · $every"
    val today = runCatching { LocalDate.parse(todayIso) }
        .getOrDefault(LocalDate.now(app.sisa.tracker.SisaDateFormats.jakartaZone))
    val (ps, pe) = app.sisa.tracker.sisaCycleBounds(today, periodStartDay)
    val charge = recurringChargeDate(ps, pe, periodStartDay, rule.dayOfMonth)
    return when {
        charge == today -> "Charged today · $every"
        charge.isBefore(today) -> "Charged ${charge.format(cycleShortFormatter)} · $every"
        else -> "Due ${charge.format(cycleShortFormatter)} · $every"
    }
}

internal fun bufferOptionIndex(bufferPercent: Int): Int {
    val idx = listOf(0, 10, 20).indexOf(bufferPercent)
    return if (idx >= 0) idx else 1
}

private fun ordinalDay(day: Int): String = when {
    day % 100 in 11..13 -> "${day}th"
    day % 10 == 1 -> "${day}st"
    day % 10 == 2 -> "${day}nd"
    day % 10 == 3 -> "${day}rd"
    else -> "${day}th"
}
