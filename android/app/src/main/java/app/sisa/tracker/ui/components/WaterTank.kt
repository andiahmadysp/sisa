package app.sisa.tracker.ui.components

import android.provider.Settings
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaGlyphs
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens
import app.sisa.tracker.ui.theme.strokeVector
import kotlin.math.PI
import kotlin.math.sin
import uniffi.sisa_core.TankMood

@Composable
fun rememberReducedMotion(): Boolean {
    val context = LocalContext.current
    val lifecycleState by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return remember(context, lifecycleState) {
        val scale = runCatching {
            Settings.Global.getFloat(
                context.contentResolver,
                Settings.Global.ANIMATOR_DURATION_SCALE,
                1f,
            )
        }.getOrDefault(1f)
        scale == 0f
    }
}

@Composable
fun rememberWaveActive(reducedMotion: Boolean): Boolean {
    val lifecycleState by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return !reducedMotion && lifecycleState.isAtLeast(Lifecycle.State.STARTED)
}

@Composable
fun WaterTank(
    mood: TankMood,
    liquidRatio: Float,
    label: String,
    note: String,
    valueText: String,
    subText: String,
    height: Dp,
    maxWaterHeight: Dp,
    listening: Boolean = false,
    compact: Boolean = false,
    wavesPaused: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val reducedMotion = rememberReducedMotion()
    val animateWaves = rememberWaveActive(reducedMotion) && !wavesPaused

    val (targetBg, targetWater, targetText, targetSoft, targetIcon) = when (mood) {
        TankMood.FINE, TankMood.NO_CAP -> TankPalette(
            colors.tankOk, colors.waterOk, colors.textOk, colors.softOk, colors.iconOk,
        )
        TankMood.LOW -> TankPalette(
            colors.tankLow, colors.waterLow, colors.textLow, colors.softLow, colors.iconLow,
        )
        TankMood.OVER, TankMood.OVER_MONTH -> TankPalette(
            colors.tankOver, colors.waterOver, colors.textOver, colors.softOver, colors.iconOver,
        )
    }

    val tankBgState = if (reducedMotion) {
        remember(targetBg) { mutableStateOf(targetBg) }
    } else {
        animateColorAsState(targetBg, animationSpec = tween(400), label = "tankBg")
    }
    val waterColorState = if (reducedMotion) {
        remember(targetWater) { mutableStateOf(targetWater) }
    } else {
        animateColorAsState(targetWater, animationSpec = tween(400), label = "waterColor")
    }

    val isOver = mood == TankMood.OVER || mood == TankMood.OVER_MONTH
    // Keep a visible coral/red wave even when over budget so the tank never reads as an empty pale box.
    val targetWaterDp = when (mood) {
        TankMood.OVER -> 36.dp.coerceAtMost(maxWaterHeight)
        TankMood.OVER_MONTH -> 46.dp.coerceAtMost(maxWaterHeight)
        else -> {
            val scaled = maxWaterHeight * liquidRatio.coerceIn(0f, 1f)
            if (scaled < 8.dp) 8.dp else scaled
        }
    }

    val waterDpState = if (reducedMotion) {
        remember(targetWaterDp) { mutableStateOf(targetWaterDp) }
    } else {
        animateDpAsState(
            targetValue = targetWaterDp,
            animationSpec = spring(
                dampingRatio = 0.72f,
                stiffness = Spring.StiffnessLow,
            ),
            label = "waterHeight",
        )
    }

    val waveScaleState = if (reducedMotion) {
        remember(listening) { mutableStateOf(1f) }
    } else {
        animateFloatAsState(
            targetValue = if (listening) 1.8f else 1f,
            animationSpec = tween(300),
            label = "waveScale",
        )
    }

    val fontScale = LocalDensity.current.fontScale.coerceAtLeast(1f)
    val baseValueSize = when {
        compact -> 56f
        valueText.length <= 8 -> 68f
        valueText.length <= 9 -> 60f
        valueText.length <= 11 -> 52f
        else -> 44f
    }
    // Keep hero number and lineHeight readable at 200% font scale without overflowing tank bounds (PRD 7.6 #2).
    val scaledValueSize = baseValueSize / fontScale * fontScale.coerceAtMost(1.25f)
    val valueFontSize = scaledValueSize.sp
    val valueLineHeight = (scaledValueSize * 1.12f).sp

    val isDry = isOver
    val glyphPath = if (isDry) SisaGlyphs.Warning else SisaGlyphs.Drop

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(height)
            .clip(RoundedCornerShape(SisaRadii.Tank))
            .background(tankBgState.value)
            .semantics(mergeDescendants = true) {
                contentDescription = "$label $valueText. $subText. $note"
            },
    ) {
        LiquidCanvas(
            waterColorState = waterColorState,
            waterHeightState = waterDpState,
            isDry = isDry,
            dryStrokeColor = colors.over,
            animateWaves = animateWaves,
            waveAmpMultiplierState = waveScaleState,
            modifier = Modifier.fillMaxSize(),
        )

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp, vertical = 24.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (!compact) {
                        Icon(
                            imageVector = strokeVector(glyphPath, 2.2f),
                            contentDescription = null,
                            tint = targetIcon,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    Text(
                        text = label,
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 16.sp,
                        color = targetText,
                    )
                }
                if (note.isNotBlank()) {
                    Text(
                        text = note,
                        fontFamily = PlusJakartaSans,
                        fontWeight = FontWeight.Medium,
                        fontSize = 13.sp,
                        color = targetSoft,
                    )
                }
            }

            Spacer(modifier = Modifier.height(6.dp))

            Text(
                text = valueText,
                style = androidx.compose.ui.text.TextStyle(
                    fontFamily = BricolageGrotesque,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = valueFontSize,
                    lineHeight = valueLineHeight,
                    letterSpacing = (-1.5).sp,
                    fontFeatureSettings = "tnum",
                    color = targetText,
                ),
                maxLines = 1,
                softWrap = false,
            )

            Text(
                text = subText,
                fontFamily = PlusJakartaSans,
                fontWeight = FontWeight.Medium,
                fontSize = 15.sp,
                lineHeight = 22.sp,
                color = targetSoft,
            )
        }
    }
}

@Composable
fun SisaDropLogo(
    modifier: Modifier = Modifier,
) {
    val colors = SisaThemeTokens.colors
    val reducedMotion = rememberReducedMotion()
    val animateWaves = rememberWaveActive(reducedMotion)

    val waterColorState = remember(colors.waterOk) { mutableStateOf(colors.waterOk) }
    val waterHeightState = remember { mutableStateOf(56.dp) }
    val waveAmpState = remember { mutableStateOf(0.8f) }

    Box(
        modifier = modifier
            .size(112.dp)
            .clip(RoundedCornerShape(SisaRadii.Tank))
            .background(colors.tankOk),
    ) {
        LiquidCanvas(
            waterColorState = waterColorState,
            waterHeightState = waterHeightState,
            isDry = false,
            dryStrokeColor = colors.over,
            animateWaves = animateWaves,
            waveAmpMultiplierState = waveAmpState,
            modifier = Modifier.fillMaxSize(),
        )
    }
}

@Composable
private fun LiquidCanvas(
    waterColorState: State<Color>,
    waterHeightState: State<Dp>,
    isDry: Boolean,
    dryStrokeColor: Color,
    animateWaves: Boolean,
    waveAmpMultiplierState: State<Float>,
    modifier: Modifier = Modifier,
) {
    // Keep State objects unread in Composition so wave animation executes strictly in the Draw phase.
    val phaseFrontState: State<Float>
    val phaseBackState: State<Float>

    if (animateWaves) {
        val transition = rememberInfiniteTransition(label = "waves")
        phaseFrontState = transition.animateFloat(
            initialValue = 0f,
            targetValue = (2 * PI).toFloat(),
            animationSpec = infiniteRepeatable(
                animation = tween(durationMillis = 4500, easing = LinearEasing),
                repeatMode = RepeatMode.Restart,
            ),
            label = "frontWave",
        )
        phaseBackState = transition.animateFloat(
            initialValue = (2 * PI).toFloat(),
            targetValue = 0f,
            animationSpec = infiniteRepeatable(
                animation = tween(durationMillis = 7000, easing = LinearEasing),
                repeatMode = RepeatMode.Restart,
            ),
            label = "backWave",
        )
    } else {
        phaseFrontState = remember { mutableStateOf(0f) }
        phaseBackState = remember { mutableStateOf(1.4f) }
    }

    Box(
        modifier = modifier.drawWithCache {
            val frontPath = Path()
            val backPath = Path()
            val dryPath = Path()
            val dryStroke = Stroke(
                width = 2.dp.toPx(),
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 8.dp.toPx())),
            )
            val dryColor = dryStrokeColor.copy(alpha = 0.35f)
            val twoPi = (2 * PI).toFloat()
            val baseAmpPx = 6.dp.toPx()
            val backOffsetPx = 5.dp.toPx()
            val dryCrestGapPx = 10.dp.toPx()
            val wavelength = (size.width / 2f).coerceAtLeast(1f)

            onDrawBehind {
                val waterColor = waterColorState.value
                val hPx = waterHeightState.value.toPx().coerceAtLeast(0f)
                if (hPx <= 0f || waterColor == Color.Transparent) return@onDrawBehind

                val phaseBack = phaseBackState.value
                val phaseFront = phaseFrontState.value
                val amp = baseAmpPx * waveAmpMultiplierState.value
                val surfaceY = size.height - hPx

                // Back drifting layer (offset -5dp, 0.55 opacity)
                fillWavePath(
                    path = backPath,
                    width = size.width,
                    height = size.height,
                    surfaceY = surfaceY - backOffsetPx,
                    amplitude = amp * 0.9f,
                    wavelength = wavelength,
                    phase = phaseBack,
                    twoPi = twoPi,
                )
                drawPath(backPath, color = waterColor.copy(alpha = if (isDry) 0.5f else 0.55f))

                // Front wave layer
                fillWavePath(
                    path = frontPath,
                    width = size.width,
                    height = size.height,
                    surfaceY = surfaceY,
                    amplitude = amp,
                    wavelength = wavelength,
                    phase = phaseFront,
                    twoPi = twoPi,
                )
                drawPath(frontPath, color = waterColor)

                // Subtle dashed over-limit line hovering above the coral wave when over budget.
                if (isDry) {
                    dryPath.reset()
                    val steps = 40
                    val lineYBase = (surfaceY - dryCrestGapPx).coerceAtLeast(12f)
                    for (i in 0..steps) {
                        val x = size.width * (i.toFloat() / steps)
                        val angle = (x / wavelength) * twoPi + phaseBack
                        val y = lineYBase + sin(angle) * (baseAmpPx * 0.65f)
                        if (i == 0) dryPath.moveTo(x, y) else dryPath.lineTo(x, y)
                    }
                    drawPath(path = dryPath, color = dryColor, style = dryStroke)
                }
            }
        },
    )
}

private fun fillWavePath(
    path: Path,
    width: Float,
    height: Float,
    surfaceY: Float,
    amplitude: Float,
    wavelength: Float,
    phase: Float,
    twoPi: Float,
) {
    path.reset()
    val steps = 36
    path.moveTo(0f, height)
    for (i in 0..steps) {
        val x = width * (i.toFloat() / steps)
        val angle = (x / wavelength) * twoPi + phase
        val y = surfaceY + sin(angle) * amplitude
        path.lineTo(x, y)
    }
    path.lineTo(width, height)
    path.close()
}

private data class TankPalette(
    val bg: Color,
    val water: Color,
    val text: Color,
    val soft: Color,
    val icon: Color,
)
