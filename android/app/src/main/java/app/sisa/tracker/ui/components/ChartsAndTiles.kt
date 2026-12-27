package app.sisa.tracker.ui.components

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaCategories
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.strokeVector
import uniffi.sisa_core.DayBar
import uniffi.sisa_core.formatRupiah

@Composable
fun CategoryTile(
    categoryId: String?,
    size: Dp = 40.dp,
    cornerRadius: Dp = 14.dp,
    iconSize: Dp = 20.dp,
    isEstimate: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val look = SisaCategories.look(categoryId)
    val bg = if (isEstimate) colors.paper else look.bg
    val fg = if (isEstimate) colors.muted else look.fg
    val iconVector = if (isEstimate) app.sisa.tracker.ui.theme.SisaGlyphs.EstimateIcon else look.icon

    val borderMod = if (isEstimate) {
        Modifier.drawWithCache {
            val stroke = Stroke(
                width = 1.5.dp.toPx(),
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx())),
            )
            val inset = 0.75.dp.toPx()
            val cr = CornerRadius(cornerRadius.toPx(), cornerRadius.toPx())
            onDrawBehind {
                drawRoundRect(
                    color = colors.line,
                    topLeft = Offset(inset, inset),
                    size = Size(this.size.width - inset * 2, this.size.height - inset * 2),
                    cornerRadius = cr,
                    style = stroke,
                )
            }
        }
    } else {
        Modifier
    }

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .size(size)
            .clip(RoundedCornerShape(cornerRadius))
            .background(bg)
            .then(borderMod),
    ) {
        Icon(
            imageVector = iconVector,
            contentDescription = null,
            tint = fg,
            modifier = Modifier.size(iconSize),
        )
    }
}

/** Shared neutral category pill matching Edit expense (clean monochrome paper/primary, no icon or pastel noise). */
@Composable
fun CategoryPill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(SisaRadii.Pill))
            .background(if (selected) colors.primary else colors.paper)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 14.dp),
    ) {
        Text(
            text = label,
            fontFamily = PlusJakartaSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 13.sp,
            color = if (selected) colors.onPrimary else colors.ink,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
fun MonthProgressBar(
    percent: Int,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val reducedMotion = rememberReducedMotion()
    val targetFraction = (percent.coerceIn(0, 100)) / 100f
    val fractionState = if (reducedMotion) {
        remember(targetFraction) { androidx.compose.runtime.mutableStateOf(targetFraction) }
    } else {
        animateFloatAsState(
            targetValue = targetFraction,
            animationSpec = tween(600),
            label = "monthProgress",
        )
    }
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(10.dp)
            .clip(RoundedCornerShape(5.dp))
            .background(colors.line),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    scaleX = fractionState.value
                    transformOrigin = TransformOrigin(0f, 0.5f)
                }
                .clip(RoundedCornerShape(5.dp))
                .background(colors.barOk),
        )
    }
}

@Composable
fun CategoryShareBar(
    fraction: Float,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(8.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(colors.line),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth(fraction.coerceIn(0f, 1f))
                .fillMaxHeight()
                .clip(RoundedCornerShape(4.dp))
                .background(colors.barOk),
        )
    }
}

@Composable
fun WeekBarChart(
    bars: List<DayBar>,
    chartTop: Long,
    limitRatio: Float,
    limitLabel: String,
    selectedIndex: Int?,
    onSelect: (Int?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val chartHeight = 112.dp
    val maxBarHeight = 92.dp
    val safeTop = chartTop.coerceAtLeast(1L).toFloat()

    Column(modifier = modifier.fillMaxWidth()) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(chartHeight),
        ) {
            // Dashed reference line at today's limit
            if (limitRatio > 0f) {
                val limitBottom = maxBarHeight * limitRatio.coerceIn(0f, 1f)
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.BottomStart)
                        .offset(y = -(limitBottom - 7.dp)),
                ) {
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .height(2.dp)
                            .drawWithCache {
                                val dash = PathEffect.dashPathEffect(
                                    floatArrayOf(6.dp.toPx(), 5.dp.toPx()),
                                )
                                val strokeWidth = 2.dp.toPx()
                                onDrawBehind {
                                    drawLine(
                                        color = colors.line,
                                        start = Offset(0f, size.height / 2f),
                                        end = Offset(size.width, size.height / 2f),
                                        strokeWidth = strokeWidth,
                                        pathEffect = dash,
                                    )
                                }
                            },
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = limitLabel,
                        fontFamily = PlusJakartaSans,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        color = colors.muted,
                        textAlign = TextAlign.End,
                        modifier = Modifier.width(30.dp),
                    )
                }
            }

            // 7 interactive columns
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(end = 34.dp),
            ) {
                bars.forEachIndexed { index, bar ->
                    val ratio = if (bar.isMissing) {
                        0f
                    } else {
                        (bar.spent.toFloat() / safeTop).coerceIn(0f, 1f)
                    }
                    val targetHeight = if (bar.isMissing) {
                        30.dp
                    } else {
                        val computed = maxBarHeight * ratio
                        if (computed < 4.dp) 4.dp else computed
                    }
                    val barColor = when {
                        bar.isOver -> colors.over
                        bar.isToday && bar.isLow -> colors.barLow
                        bar.isToday -> colors.barOk
                        else -> colors.bar
                    }
                    val dimmed = selectedIndex != null && selectedIndex != index
                    val showLabel = if (selectedIndex == null) {
                        bar.isOver || bar.isToday
                    } else {
                        selectedIndex == index
                    }
                    val a11yDesc = remember(bar.dayLabel, bar.spent, bar.limit) {
                        "${bar.dayLabel}: spent ${formatRupiah(bar.spent)}, limit ${formatRupiah(bar.limit)}"
                    }

                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .alpha(if (dimmed) 0.4f else 1f)
                            .clickable(
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                                role = Role.Button,
                                onClick = {
                                    onSelect(if (selectedIndex == index) null else index)
                                },
                            )
                            .semantics { contentDescription = a11yDesc },
                        contentAlignment = Alignment.BottomCenter,
                    ) {
                        Box(
                            modifier = Modifier
                                .width(32.dp)
                                .height(targetHeight)
                                .drawWithCache {
                                    val barW = 26.dp.toPx()
                                    val left = (size.width - barW) / 2f
                                    val topR = CornerRadius(10.dp.toPx(), 10.dp.toPx())
                                    val botR = CornerRadius(4.dp.toPx(), 4.dp.toPx())
                                    val path = Path().apply {
                                        addRoundRect(
                                            RoundRect(
                                                left = left,
                                                top = 0f,
                                                right = left + barW,
                                                bottom = size.height,
                                                topLeftCornerRadius = topR,
                                                topRightCornerRadius = topR,
                                                bottomRightCornerRadius = botR,
                                                bottomLeftCornerRadius = botR,
                                            ),
                                        )
                                    }
                                    val missingStroke = Stroke(
                                        width = 2.dp.toPx(),
                                        pathEffect = PathEffect.dashPathEffect(
                                            floatArrayOf(5.dp.toPx(), 4.dp.toPx()),
                                        ),
                                    )
                                    val cutY = 18.dp.toPx()
                                    val cutPivotY = 20.dp.toPx()
                                    val cutH = 4.dp.toPx()
                                    onDrawBehind {
                                        if (bar.isMissing) {
                                            drawPath(
                                                path = path,
                                                color = colors.bar,
                                                style = missingStroke,
                                            )
                                        } else {
                                            drawPath(path = path, color = barColor)
                                            // Diagonal cut marking outliers > 2.5x limit (PRD 7.5).
                                            if (bar.isCapped) {
                                                rotate(
                                                    degrees = -14f,
                                                    pivot = Offset(size.width / 2f, cutPivotY),
                                                ) {
                                                    drawRect(
                                                        color = colors.card,
                                                        topLeft = Offset(0f, cutY),
                                                        size = Size(size.width, cutH),
                                                    )
                                                }
                                            }
                                        }
                                    }
                                },
                        )

                        if (showLabel && !bar.isMissing) {
                            Text(
                                text = bar.valueLabel,
                                fontFamily = PlusJakartaSans,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                color = colors.ink,
                                textAlign = TextAlign.Center,
                                maxLines = 1,
                                modifier = Modifier
                                    .align(Alignment.BottomCenter)
                                    .padding(bottom = targetHeight + 4.dp),
                            )
                        }
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(6.dp))

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(end = 34.dp),
        ) {
            bars.forEach { bar ->
                Text(
                    text = bar.dayLabel,
                    fontFamily = PlusJakartaSans,
                    fontSize = 11.sp,
                    lineHeight = 16.sp,
                    fontWeight = if (bar.isToday) FontWeight.Bold else FontWeight.Medium,
                    color = if (bar.isToday) colors.ink else colors.muted,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
fun SegmentedToggle(
    options: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    Row(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = modifier
            .clip(RoundedCornerShape(SisaRadii.Button))
            .background(colors.line)
            .padding(4.dp),
    ) {
        options.forEachIndexed { idx, label ->
            val selected = idx == selectedIndex
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .weight(1f)
                    .height(48.dp)
                    .clip(RoundedCornerShape(SisaRadii.Chip))
                    .background(if (selected) colors.card else Color.Transparent)
                    .clickable(role = Role.RadioButton) { onSelect(idx) },
            ) {
                Text(
                    text = label,
                    fontFamily = PlusJakartaSans,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold,
                    color = colors.ink,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
fun SisaSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val reducedMotion = rememberReducedMotion()
    val density = LocalDensity.current
    val targetOffsetPx = with(density) { (if (checked) 24.dp else 0.dp).toPx() }
    val thumbOffsetPxState = if (reducedMotion) {
        remember(targetOffsetPx) { androidx.compose.runtime.mutableStateOf(targetOffsetPx) }
    } else {
        animateFloatAsState(
            targetValue = targetOffsetPx,
            animationSpec = tween(200),
            label = "switchThumb",
        )
    }
    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .size(width = 56.dp, height = 48.dp)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                role = Role.Switch,
            ) { onCheckedChange(!checked) }
            .semantics { contentDescription = label },
    ) {
        Box(
            modifier = Modifier
                .size(width = 56.dp, height = 32.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(if (checked) colors.primary else colors.line)
                .padding(4.dp),
        ) {
            Box(
                modifier = Modifier
                    .graphicsLayer { translationX = thumbOffsetPxState.value }
                    .size(24.dp)
                    .clip(CircleShape)
                    .background(colors.card),
            )
        }
    }
}

@Composable
fun SisaEqualizer(
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val reducedMotion = rememberReducedMotion()
    val heights = remember { listOf(14.dp, 26.dp, 32.dp, 20.dp, 12.dp) }
    // Single shared transition + Draw-phase scaleY avoids 5 independent clocks and Layout thrashing.
    val sharedTransition = if (reducedMotion) null else rememberInfiniteTransition(label = "eq")
    val barScales = heights.indices.map { idx ->
        sharedTransition?.animateFloat(
            initialValue = 0.35f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(
                animation = tween(durationMillis = 400, delayMillis = idx * 100),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "eqBar$idx",
        )
    }

    Row(
        horizontalArrangement = Arrangement.spacedBy(3.dp),
        verticalAlignment = Alignment.CenterVertically,
        modifier = modifier.height(32.dp),
    ) {
        heights.forEachIndexed { idx, baseHeight ->
            val scaleState = barScales[idx]
            Box(
                modifier = Modifier
                    .width(5.dp)
                    .height(baseHeight)
                    .graphicsLayer {
                        scaleY = scaleState?.value ?: 0.8f
                        transformOrigin = TransformOrigin(0.5f, 1f)
                    }
                    .clip(RoundedCornerShape(3.dp))
                    .background(colors.barOk),
            )
        }
    }
}
