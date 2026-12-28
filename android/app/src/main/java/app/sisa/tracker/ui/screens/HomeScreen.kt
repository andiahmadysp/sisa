package app.sisa.tracker.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.derivedStateOf
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import app.sisa.tracker.ToastState
import app.sisa.tracker.ui.components.CategoryPill
import app.sisa.tracker.ui.components.CategoryTile
import app.sisa.tracker.ui.components.MonthProgressBar
import app.sisa.tracker.ui.components.SisaEqualizer
import app.sisa.tracker.ui.components.WaterTank
import app.sisa.tracker.ui.components.WeekBarChart
import app.sisa.tracker.ui.components.rememberReducedMotion
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaCategories
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaSpacing
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.formatRupiahFast
import app.sisa.tracker.ui.theme.strokeVector
import app.sisa.tracker.voice.VoiceUiFeedback
import kotlin.math.abs
import uniffi.sisa_core.BudgetSnapshot
import uniffi.sisa_core.HomeSnapshot
import uniffi.sisa_core.ParseResult
import uniffi.sisa_core.RepeatChip
import uniffi.sisa_core.TankMood
import uniffi.sisa_core.formatRupiah
import uniffi.sisa_core.formatShortMoney
import dev.chrisbanes.haze.HazeInputScale
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HomeScreen(
    dateTitle: String,
    home: HomeSnapshot,
    previewBudget: BudgetSnapshot,
    parsedPreview: ParseResult?,
    inputText: String,
    isTyping: Boolean,
    isListening: Boolean,
    partialTranscript: String,
    voiceFeedback: VoiceUiFeedback,
    toast: ToastState?,
    pickingCategory: Boolean,
    onInputTextChange: (String) -> Unit,
    onFocusChange: (Boolean) -> Unit,
    onSubmit: () -> Unit,
    onMicOrStopClick: () -> Unit,
    onCancelListening: () -> Unit,
    onRepeatChipClick: (RepeatChip) -> Unit,
    onOpenSettings: () -> Unit,
    onOpenMonth: () -> Unit,
    onToastTap: () -> Unit,
    onUndo: () -> Unit,
    onPickCategory: (String) -> Unit,
    onDismissPicker: () -> Unit,
    onDownloadVoiceModel: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    val focusManager = LocalFocusManager.current
    val reducedMotion = rememberReducedMotion()
    var selectedBar by remember { mutableStateOf<Int?>(null) }
    var isFieldFocused by remember { mutableStateOf(false) }
    var inputOverlayDismissed by remember { mutableStateOf(false) }
    var lastPreviewItems by remember { mutableStateOf<List<uniffi.sisa_core.ParsedItem>>(emptyList()) }
    var lastPreviewBudget by remember { mutableStateOf<BudgetSnapshot?>(null) }
    var lastPreviewHadAmount by remember { mutableStateOf(false) }

    // Isolated leaf composable keeps WindowInsets.ime reads out of HomeScreen composition (0 recompositions per IME frame).
    ClearFocusOnImeDismiss(
        isFieldFocused = isFieldFocused,
        inputTextIsEmpty = inputText.isEmpty(),
        onDismiss = { focusManager.clearFocus() },
    )
    LaunchedEffect(isTyping, inputText) {
        if (!isTyping) {
            inputOverlayDismissed = false
        } else if (inputText.isNotEmpty()) {
            inputOverlayDismissed = false
        }
    }

    val hazeState = rememberHazeState()
    val frostAlpha = if (colors.paper.luminance() < 0.5f) 0.58f else 0.62f
    val overlayBlurStyle = remember(colors.paper, frostAlpha) {
        HazeStyle(
            backgroundColor = colors.paper,
            tints = listOf(HazeTint(colors.paper.copy(alpha = frostAlpha))),
            blurRadius = 22.dp,
            noiseFactor = 0f,
        )
    }

    val previewing = isTyping && parsedPreview != null && parsedPreview.hasAnyAmount
    val shownBudget = if (previewing) previewBudget else home.budget
    val showTypingOverlay = isTyping && !inputOverlayDismissed
    val showPickerOverlay = pickingCategory && toast?.isDeleted == false
    val showBlurOverlay = showPickerOverlay || showTypingOverlay

    // Pause WaterTank waves immediately on open and delay resuming until IME close + blur exit settle (320ms).
    var wavesPaused by remember { mutableStateOf(false) }
    LaunchedEffect(showBlurOverlay) {
        if (showBlurOverlay) {
            wavesPaused = true
        } else {
            delay(320L)
            wavesPaused = false
        }
    }

    // Snapshot preview content so the card keeps showing the saved row while animating closed.
    LaunchedEffect(parsedPreview, previewBudget, previewing) {
        if (previewing) {
            lastPreviewItems = parsedPreview.items
            lastPreviewBudget = previewBudget
            lastPreviewHadAmount = true
        } else if (isTyping && inputText.isNotEmpty() && parsedPreview != null) {
            lastPreviewItems = emptyList()
            lastPreviewHadAmount = false
        }
    }

    val dateTitleAlpha by animateFloatAsState(
        targetValue = if (showBlurOverlay) 0f else 1f,
        animationSpec = if (reducedMotion) snap() else tween(180, easing = FastOutSlowInEasing),
        label = "homeDateAlpha",
    )

    val tankCopy = buildTankCopy(shownBudget, previewing)
    val note = if (shownBudget.hasCap) {
        if (shownBudget.daysLeft == 1) "Last day" else "${shownBudget.daysLeft} days left"
    } else {
        ""
    }

    val dismissActiveOverlay: () -> Unit = {
        when {
            isListening -> onCancelListening()
            showPickerOverlay -> onDismissPicker()
            showTypingOverlay -> {
                focusManager.clearFocus()
                if (inputText.isEmpty()) {
                    onFocusChange(false)
                } else {
                    inputOverlayDismissed = true
                }
            }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.paper)
            .systemBarsPadding()
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = dismissActiveOverlay,
            ),
    ) {
        // Layer 1: Complete Home feed stays mounted at full height inside hazeSource (never hides on input focus).
        // hazeSource precedes background(colors.paper) so the opaque paper fill is captured inside the blur layer.
        Column(
            modifier = Modifier
                .fillMaxSize()
                .hazeSource(hazeState)
                .background(colors.paper),
        ) {
            // Top bar: date shown calmly on Home and faded out only during blur state.
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(60.dp)
                    .padding(start = 24.dp, end = SisaSpacing.ScreenMargin, top = 8.dp),
            ) {
                Text(
                    text = dateTitle,
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 18.sp,
                    color = colors.ink,
                    modifier = Modifier
                        .weight(1f)
                        .graphicsLayer { alpha = dateTitleAlpha },
                )
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .size(48.dp)
                        .clip(RoundedCornerShape(SisaRadii.IconButton))
                        .background(colors.card)
                        .clickable(role = Role.Button, onClick = onOpenSettings)
                        .semantics { contentDescription = "Settings" },
                ) {
                    Icon(
                        imageVector = strokeVector(SisaGlyphs.Sliders),
                        contentDescription = null,
                        tint = colors.ink,
                        modifier = Modifier.size(22.dp),
                    )
                }
            }

            Column(
                verticalArrangement = Arrangement.spacedBy(SisaSpacing.CardGap),
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(start = SisaSpacing.ScreenMargin, end = SisaSpacing.ScreenMargin, top = 8.dp, bottom = 104.dp),
            ) {
                WaterTank(
                    mood = home.budget.mood,
                    liquidRatio = home.budget.liquidRatio.toFloat(),
                    label = buildTankCopy(home.budget, false).label,
                    note = if (home.budget.hasCap) {
                        if (home.budget.daysLeft == 1) "Last day" else "${home.budget.daysLeft} days left"
                    } else {
                        ""
                    },
                    valueText = buildTankCopy(home.budget, false).value,
                    subText = buildTankCopy(home.budget, false).sub,
                    height = 360.dp,
                    maxWaterHeight = 176.dp,
                    listening = isListening,
                    wavesPaused = wavesPaused,
                    modifier = Modifier.clickable(enabled = !home.budget.hasCap) {
                        onOpenSettings()
                    },
                )

                // Voice model missing action chip (no modal error dialog, PRD 5.6)
                if (voiceFeedback.showDownloadButton && !isListening) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(SisaRadii.Banner))
                            .background(colors.tankLow)
                            .padding(horizontal = 18.dp, vertical = 10.dp),
                    ) {
                        Text(
                            text = "Indonesian voice missing",
                            fontFamily = PlusJakartaSans,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                            color = colors.textLow,
                        )
                        BannerButton(
                            text = "Download Indonesian voice",
                            onClick = onDownloadVoiceModel,
                        )
                    }
                }

                // Month & 7-day chart card — stays visible beneath the frosted blur overlay while typing.
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(SisaRadii.Card))
                        .background(colors.card)
                        .padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 16.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button, onClick = onOpenMonth),
                    ) {
                        Row(
                            verticalAlignment = Alignment.Bottom,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Text(
                                text = if (home.budget.hasCap) {
                                    formatRupiah(home.budget.leftMonth)
                                } else {
                                    "Set a cap"
                                },
                                fontFamily = BricolageGrotesque,
                                fontWeight = FontWeight.Bold,
                                fontSize = 24.sp,
                                color = colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (home.budget.hasCap) {
                                Text(
                                    text = "left this month",
                                    fontFamily = PlusJakartaSans,
                                    fontWeight = FontWeight.Medium,
                                    fontSize = 14.sp,
                                    color = colors.muted,
                                    modifier = Modifier.padding(bottom = 2.dp),
                                )
                            }
                        }
                        Icon(
                            imageVector = strokeVector(SisaGlyphs.Chevron),
                            contentDescription = "Open Month",
                            tint = colors.ink,
                            modifier = Modifier.size(22.dp),
                        )
                    }

                    Spacer(modifier = Modifier.height(6.dp))
                    MonthProgressBar(percent = home.budget.monthUsedPercent)
                    Spacer(modifier = Modifier.height(8.dp))
                    Text(
                        text = "${formatRupiah(home.monthSpent)} spent" +
                            if (home.budget.hasCap) "" else " this month",
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Medium,
                        fontSize = 14.sp,
                        color = colors.muted,
                    )
                    Spacer(modifier = Modifier.height(20.dp))

                    WeekBarChart(
                        bars = home.weekBars,
                        chartTop = home.chartTop,
                        limitRatio = home.limitRatio.toFloat(),
                        limitLabel = if (home.budget.dailyLimit > 0) {
                            formatShortMoney(home.budget.dailyLimit)
                        } else {
                            ""
                        },
                        selectedIndex = selectedBar,
                        onSelect = { selectedBar = it },
                    )
                }
            }
        }

        // Layer 2: Frosted macOS-style Haze blur overlay (static full-screen so IME animations never re-rasterize blur).
        AnimatedVisibility(
            visible = showBlurOverlay,
            enter = fadeIn(if (reducedMotion) snap() else tween(200, easing = FastOutSlowInEasing)),
            exit = fadeOut(if (reducedMotion) snap() else tween(140, easing = FastOutSlowInEasing)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .hazeEffect(state = hazeState, style = overlayBlurStyle) {
                        // 0.5x texture downscale cuts GPU blur fill-rate 4x with indistinguishable frosted softness.
                        inputScale = HazeInputScale.Fixed(0.5f)
                    }
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = dismissActiveOverlay,
                    ),
            )
        }

        // Layer 3: Single unified Input + Budget Meter card (imePadding lives here so blur behind stays static).
        val isCardExpanded = showTypingOverlay && (inputText.isNotEmpty() || home.repeatChips.isNotEmpty())
        val cardPadH = if (isCardExpanded) 16.dp else 8.dp
        val cardPadTop = if (isCardExpanded) 16.dp else 8.dp
        val cardPadBottom = if (isCardExpanded) 14.dp else 8.dp
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .imePadding()
                .padding(start = SisaSpacing.ScreenMargin, end = SisaSpacing.ScreenMargin, top = 8.dp, bottom = 16.dp)
                .clip(HomeInputCardShape)
                .background(colors.card)
                .then(
                    if (showBlurOverlay) {
                        Modifier.border(1.dp, colors.line.copy(alpha = 0.8f), HomeInputCardShape)
                    } else {
                        Modifier
                    },
                )
                .padding(
                    start = cardPadH,
                    end = cardPadH,
                    top = cardPadTop,
                    bottom = cardPadBottom,
                ),
        ) {
            AnimatedVisibility(
                visible = showTypingOverlay && inputText.isNotEmpty(),
                enter = if (reducedMotion) {
                    fadeIn(snap())
                } else {
                    fadeIn(tween(160, easing = FastOutSlowInEasing)) +
                        expandVertically(tween(200, easing = FastOutSlowInEasing), expandFrom = Alignment.Bottom)
                },
                exit = if (reducedMotion) {
                    fadeOut(snap())
                } else {
                    fadeOut(tween(100, easing = FastOutSlowInEasing)) +
                        shrinkVertically(tween(140, easing = FastOutSlowInEasing), shrinkTowards = Alignment.Bottom)
                },
            ) {
                val items = if (inputText.isNotEmpty()) parsedPreview?.items.orEmpty() else lastPreviewItems
                val showMeter = if (inputText.isNotEmpty()) previewing else lastPreviewHadAmount
                val meterBudget = if (inputText.isNotEmpty()) shownBudget else (lastPreviewBudget ?: home.budget)
                Column(
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.padding(bottom = 12.dp),
                ) {
                    if (items.isEmpty()) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 4.dp),
                        ) {
                            CategoryTile(categoryId = null)
                            Text(
                                text = "Add an amount, like kopi 18",
                                fontFamily = PlusJakartaSans,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.Medium,
                                color = colors.muted,
                            )
                        }
                    } else {
                        items.forEach { item ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 2.dp),
                            ) {
                                CategoryTile(
                                    categoryId = item.categoryId,
                                    size = 42.dp,
                                    cornerRadius = 14.dp,
                                    iconSize = 20.dp,
                                )
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = item.name,
                                        fontFamily = PlusJakartaSans,
                                        fontSize = 15.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        color = colors.ink,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = if (item.needsCheck) {
                                            item.checkReason ?: "Check amount"
                                        } else {
                                            item.categoryLabel ?: "No category"
                                        },
                                        fontFamily = PlusJakartaSans,
                                        fontSize = 12.sp,
                                        fontWeight = if (item.needsCheck) FontWeight.Bold else FontWeight.Medium,
                                        color = if (item.needsCheck) colors.barLow else colors.muted,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                Text(
                                    text = formatRupiahFast(item.amount),
                                    fontFamily = BricolageGrotesque,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 18.sp,
                                    color = colors.ink,
                                )
                            }
                        }
                    }

                    if (showMeter) {
                        BudgetMeterSection(budget = meterBudget, reducedMotion = reducedMotion)
                    }
                }
            }

            // Repeat chips inside expanded card when focused and empty.
            AnimatedVisibility(
                visible = showTypingOverlay && inputText.isEmpty() && home.repeatChips.isNotEmpty(),
                enter = if (reducedMotion) {
                    fadeIn(snap())
                } else {
                    fadeIn(tween(160, easing = FastOutSlowInEasing)) +
                        expandVertically(tween(180, easing = FastOutSlowInEasing), expandFrom = Alignment.Bottom)
                },
                exit = if (reducedMotion) {
                    fadeOut(snap())
                } else {
                    fadeOut(tween(100, easing = FastOutSlowInEasing)) +
                        shrinkVertically(tween(150, easing = FastOutSlowInEasing), shrinkTowards = Alignment.Bottom)
                },
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 12.dp)
                        .horizontalScroll(rememberScrollState()),
                ) {
                    home.repeatChips.take(3).forEach { chip ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier
                                .heightIn(min = 48.dp)
                                .clip(RoundedCornerShape(SisaRadii.Chip))
                                .background(colors.paper)
                                .clickable(role = Role.Button) {
                                    focusManager.clearFocus()
                                    onRepeatChipClick(chip)
                                }
                                .padding(start = 8.dp, end = 12.dp),
                        ) {
                            CategoryTile(
                                categoryId = chip.categoryId,
                                size = 28.dp,
                                cornerRadius = 10.dp,
                                iconSize = 16.dp,
                            )
                            Text(
                                text = chip.label,
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 13.sp,
                                color = colors.ink,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }

            // Embedded pill input bar with circular action button inside (same node across idle & typing).
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(if (isCardExpanded) 56.dp else 48.dp)
                    .clip(RoundedCornerShape(28.dp))
                    .background(if (isCardExpanded) colors.paper else Color.Transparent)
                    .padding(start = 16.dp, end = 4.dp),
            ) {
                Box(
                    contentAlignment = Alignment.CenterStart,
                    modifier = Modifier.weight(1f),
                ) {
                    if (isListening) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            SisaEqualizer()
                            Text(
                                text = partialTranscript.ifBlank { "Listening…" },
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.Medium,
                                fontSize = 16.sp,
                                color = if (partialTranscript.isBlank()) colors.muted else colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    } else {
                        BasicTextField(
                            value = inputText,
                            onValueChange = onInputTextChange,
                            singleLine = true,
                            textStyle = TextStyle(
                                fontFamily = PlusJakartaSans,
                                fontWeight = FontWeight.Medium,
                                fontSize = 16.sp,
                                color = colors.ink,
                            ),
                            cursorBrush = SolidColor(colors.barOk),
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                            keyboardActions = KeyboardActions(onSend = {
                                onSubmit()
                                focusManager.clearFocus()
                            }),
                            decorationBox = { inner ->
                                Box(
                                    contentAlignment = Alignment.CenterStart,
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    if (inputText.isEmpty()) {
                                        Text(
                                            text = if (isTyping && !voiceFeedback.failed) {
                                                "e.g. kopi 18"
                                            } else {
                                                voiceFeedback.placeholder
                                            },
                                            fontFamily = PlusJakartaSans,
                                            fontWeight = FontWeight.Medium,
                                            fontSize = 16.sp,
                                            color = if (voiceFeedback.failed) colors.ink else colors.muted,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    inner()
                                }
                            },
                            modifier = Modifier
                                .fillMaxWidth()
                                .onFocusChanged { state ->
                                    isFieldFocused = state.isFocused
                                    if (state.isFocused) {
                                        inputOverlayDismissed = false
                                    }
                                    onFocusChange(state.isFocused)
                                },
                        )
                    }
                }

                val modeIcon = when {
                    isListening -> SisaGlyphs.Stop
                    inputText.isNotBlank() -> SisaGlyphs.Send
                    voiceFeedback.permissionDenied -> SisaGlyphs.MicOff
                    else -> SisaGlyphs.Mic
                }
                val modeLabel = when {
                    isListening -> "Stop listening"
                    inputText.isNotBlank() -> "Save"
                    voiceFeedback.permissionDenied -> "Allow microphone"
                    else -> "Speak"
                }

                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .size(48.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button) {
                            if (!isListening && inputText.isNotBlank()) {
                                onSubmit()
                                focusManager.clearFocus()
                            } else {
                                onMicOrStopClick()
                            }
                        }
                        .semantics { contentDescription = modeLabel },
                ) {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(44.dp)
                            .clip(CircleShape)
                            .background(colors.primary),
                    ) {
                        AnimatedContent(
                            targetState = modeIcon,
                            transitionSpec = {
                                if (reducedMotion) {
                                    fadeIn(snap()) togetherWith fadeOut(snap())
                                } else {
                                    (fadeIn(tween(140)) + scaleIn(initialScale = 0.82f, animationSpec = tween(140))) togetherWith
                                        (fadeOut(tween(110)) + scaleOut(targetScale = 0.82f, animationSpec = tween(110)))
                                }
                            },
                            label = "actionIcon",
                        ) { iconPath ->
                            Icon(
                                imageVector = strokeVector(
                                    iconPath,
                                    strokeWidth = if (iconPath == SisaGlyphs.Send) 2.4f else 2f,
                                ),
                                contentDescription = null,
                                tint = colors.onPrimary,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
            }
        }

        // Category picker popup & Saved/Deleted toast stacked above the dock.
        Column(
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .imePadding()
                .padding(start = 16.dp, end = 16.dp, bottom = 92.dp),
        ) {
            AnimatedVisibility(
                visible = showPickerOverlay,
                enter = fadeIn(if (reducedMotion) snap() else tween(180)),
                exit = fadeOut(if (reducedMotion) snap() else tween(160)),
            ) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(SisaRadii.Picker))
                        .background(colors.card)
                        .border(1.dp, colors.line.copy(alpha = 0.8f), RoundedCornerShape(SisaRadii.Picker))
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) {}
                        .padding(16.dp),
                ) {
                    val currentCat = toast?.entry?.categoryId
                    SisaCategories.all.forEach { cat ->
                        CategoryPill(
                            label = cat.label,
                            selected = currentCat == cat.code,
                            onClick = { onPickCategory(cat.code) },
                        )
                    }
                }
            }

            AnimatedVisibility(
                visible = toast != null && !isListening && !isTyping,
                enter = if (reducedMotion) {
                    fadeIn(snap())
                } else {
                    slideInVertically(
                        animationSpec = tween(220, easing = FastOutSlowInEasing),
                        initialOffsetY = { it / 2 },
                    ) + fadeIn(tween(180, easing = FastOutSlowInEasing))
                },
                exit = if (reducedMotion) {
                    fadeOut(snap())
                } else {
                    slideOutVertically(
                        animationSpec = tween(160, easing = FastOutSlowInEasing),
                        targetOffsetY = { it / 3 },
                    ) + fadeOut(tween(140, easing = FastOutSlowInEasing))
                },
            ) {
                toast?.let { state ->
                    SavedToastBar(
                        toast = state,
                        onMainClick = onToastTap,
                        onUndoClick = onUndo,
                    )
                }
            }
        }
    }
}

@Composable
fun SavedToastBar(
    toast: ToastState,
    onMainClick: () -> Unit,
    onUndoClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val entry = toast.entry
    val catLabel = entry.categoryId?.let { SisaCategories.look(it).label }
    val subtitle = when {
        toast.isDeleted -> "Deleted"
        entry.categoryId == "transfer" -> "Moved money, not counted"
        catLabel != null -> "Saved to $catLabel. Tap to change."
        else -> "Saved without category. Tap to change."
    }

    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = modifier
            .fillMaxWidth()
            .shadow(16.dp, RoundedCornerShape(SisaRadii.Toast))
            .clip(RoundedCornerShape(SisaRadii.Toast))
            .background(colors.toast),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier
                .weight(1f)
                .heightIn(min = 76.dp)
                .clickable(enabled = !toast.isDeleted, role = Role.Button, onClick = onMainClick)
                .padding(start = 14.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
        ) {
            CategoryTile(
                categoryId = entry.categoryId,
                size = 48.dp,
                cornerRadius = 18.dp,
                iconSize = 24.dp,
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "${entry.name} ${formatRupiah(entry.amount)}",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                    lineHeight = 22.sp,
                    color = Color.White,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Medium,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                    color = colors.toastSubtitle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .heightIn(min = 48.dp)
                .padding(end = 8.dp)
                .clip(RoundedCornerShape(14.dp))
                .clickable(role = Role.Button, onClick = onUndoClick)
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            Text(
                text = "Undo",
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Bold,
                fontSize = 14.sp,
                color = colors.toastUndo,
            )
        }
    }
}

@Composable
private fun BudgetMeterSection(
    budget: BudgetSnapshot,
    reducedMotion: Boolean,
) {
    val colors = SisaThemeTokens.colors
    if (!budget.hasCap) {
        Text(
            text = "Spent today: ${formatRupiahFast(budget.spentToday)} · Set a monthly cap in Settings",
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Medium,
            fontSize = 12.sp,
            color = colors.muted,
        )
        return
    }

    val isOver = budget.leftToday < 0L || budget.mood == TankMood.OVER_MONTH || budget.fixedBillsExceedCap
    val isLow = budget.mood == TankMood.LOW
    val safeLimit = budget.dailyLimit.coerceAtLeast(1L)
    val targetFill = (budget.spentToday.toFloat() / safeLimit.toFloat()).coerceIn(0f, 1f)
    val animatedFill by animateFloatAsState(
        targetValue = targetFill,
        animationSpec = if (reducedMotion) snap() else tween(200, easing = FastOutSlowInEasing),
        label = "meterFill",
    )
    val overRatio = if (budget.leftToday < 0L) {
        (abs(budget.leftToday).toFloat() / safeLimit.toFloat()).coerceIn(0f, 1f)
    } else {
        0f
    }
    val overflowWidth by animateDpAsState(
        targetValue = 18.dp + 38.dp * overRatio,
        animationSpec = if (reducedMotion) snap() else tween(200, easing = FastOutSlowInEasing),
        label = "meterOverflow",
    )

    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (isOver) {
                // Soft coral limit track + 4dp gap + dark-red overflow segment matching the mockup.
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(12.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .height(12.dp)
                            .clip(CircleShape)
                            .background(colors.tankOver),
                    )
                    Box(
                        modifier = Modifier
                            .width(overflowWidth)
                            .height(12.dp)
                            .clip(CircleShape)
                            .background(colors.over),
                    )
                }
            } else {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(12.dp)
                        .clip(CircleShape)
                        .background(colors.line),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(animatedFill)
                            .height(12.dp)
                            .clip(CircleShape)
                            .background(if (isLow) colors.barLow else colors.barOk),
                    )
                }
            }

            Text(
                text = if (budget.fixedBillsExceedCap) {
                    "Fixed bills are higher than your cap"
                } else {
                    "Today's limit ${formatRupiahFast(budget.dailyLimit)}"
                },
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Medium,
                fontSize = 12.sp,
                color = colors.muted,
            )
        }

        // Crisp 3-column summary: Today | Tomorrow | Days left
        Row(
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            val todayValue = when {
                budget.fixedBillsExceedCap -> "${formatRupiahFast(abs(budget.free))} over"
                budget.mood == TankMood.OVER_MONTH -> "${formatRupiahFast(abs(budget.leftMonth))} over"
                budget.leftToday < 0L -> "${formatRupiahFast(abs(budget.leftToday))} over"
                else -> "${formatRupiahFast(budget.leftToday)} left"
            }
            val todayColor = when {
                isOver -> colors.over
                isLow -> colors.barLow
                else -> colors.textOk
            }
            MeterStatColumn(
                label = "Today",
                value = todayValue,
                valueColor = todayColor,
                modifier = Modifier.weight(1.3f),
            )
            MeterStatColumn(
                label = "Tomorrow",
                value = budget.tomorrowLimit?.let(::formatRupiahFast) ?: "Last day",
                valueColor = colors.ink,
                modifier = Modifier.weight(1.1f),
            )
            MeterStatColumn(
                label = "Days left",
                value = budget.daysLeft.toString(),
                valueColor = colors.ink,
                modifier = Modifier.weight(0.65f),
            )
        }
    }
}

@Composable
private fun MeterStatColumn(
    label: String,
    value: String,
    valueColor: Color,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    Column(
        verticalArrangement = Arrangement.spacedBy(2.dp),
        modifier = modifier,
    ) {
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Medium,
            fontSize = 12.sp,
            color = colors.muted,
            maxLines = 1,
        )
        Text(
            text = value,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Bold,
            fontSize = 15.sp,
            color = valueColor,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun BannerButton(
    text: String,
    onClick: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(SisaRadii.Chip))
            .background(colors.card)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp),
    ) {
        Text(
            text = text,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.Bold,
            fontSize = 13.sp,
            color = colors.ink,
            maxLines = 1,
        )
    }
}

private val HomeInputCardShape = RoundedCornerShape(28.dp)

@Composable
private fun ClearFocusOnImeDismiss(
    isFieldFocused: Boolean,
    inputTextIsEmpty: Boolean,
    onDismiss: () -> Unit,
) {
    val density = LocalDensity.current
    val imeInsets = WindowInsets.ime
    val isImeOpen by remember(imeInsets, density) {
        derivedStateOf { imeInsets.getBottom(density) > 0 }
    }
    var keyboardAppearedSinceFocus by remember { mutableStateOf(false) }

    LaunchedEffect(isImeOpen, isFieldFocused, inputTextIsEmpty) {
        if (isFieldFocused) {
            if (isImeOpen) {
                keyboardAppearedSinceFocus = true
            } else if (keyboardAppearedSinceFocus && inputTextIsEmpty) {
                onDismiss()
            }
        } else {
            keyboardAppearedSinceFocus = false
        }
    }
}

private data class TankCopy(val label: String, val value: String, val sub: String)

private fun buildTankCopy(budget: BudgetSnapshot, previewing: Boolean): TankCopy {
    if (!budget.hasCap) {
        return TankCopy(
            label = "Spent today",
            value = formatRupiah(budget.spentToday),
            sub = "Set a monthly cap",
        )
    }
    if (budget.fixedBillsExceedCap) {
        return TankCopy(
            label = "Over your monthly cap by",
            value = formatRupiah(abs(budget.free)),
            sub = "Fixed bills are higher than your cap",
        )
    }
    if (budget.mood == TankMood.OVER_MONTH) {
        return TankCopy(
            label = if (previewing) "Buy it and you pass the cap by" else "Over your monthly cap by",
            value = formatRupiah(abs(budget.leftMonth)),
            sub = "Nothing left for this month",
        )
    }
    val label = when {
        previewing && budget.leftToday < 0 -> "Buy it and you're over by"
        previewing -> "Left if you buy it"
        budget.mood == TankMood.OVER -> "Over today by"
        budget.mood == TankMood.LOW -> "Running low"
        else -> "Left today"
    }
    val tomorrow = budget.tomorrowLimit
    val sub = when {
        previewing && budget.eatsIntoBuffer -> "This eats into your buffer"
        budget.mood == TankMood.OVER && tomorrow != null ->
            "Tomorrow's limit drops to ${formatRupiah(tomorrow)}"
        budget.mood == TankMood.OVER -> "Last day of the month"
        else -> "of ${formatRupiah(budget.dailyLimit)} for today"
    }
    return TankCopy(
        label = label,
        value = formatRupiah(abs(budget.leftToday)),
        sub = sub,
    )
}
