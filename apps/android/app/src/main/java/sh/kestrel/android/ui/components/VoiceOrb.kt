package sh.kestrel.android.ui.components

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import sh.kestrel.android.ui.theme.LocalPalette

enum class OrbMode { Idle, Listening, Processing, Disabled }

/**
 * The floating voice orb: an accent ring around a slowly pulsing core. While listening the core
 * follows the microphone level; while processing the ring sweeps.
 */
@Composable
fun VoiceOrb(
    mode: OrbMode,
    level: Float,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 76.dp,
) {
    val p = LocalPalette.current
    val t = rememberInfiniteTransition(label = "orb")
    val breathe by t.animateFloat(
        initialValue = 0.82f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(1200, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "breathe",
    )
    val sweep by t.animateFloat(0f, 360f, infiniteRepeatable(tween(1100)), label = "sweep")
    val lvl by animateFloatAsState(if (mode == OrbMode.Listening) level else 0f, tween(90), label = "level")

    val description = when (mode) {
        OrbMode.Idle -> "Speak a command"
        OrbMode.Listening -> "Listening. Tap to stop"
        OrbMode.Processing -> "Recognizing"
        OrbMode.Disabled -> "Voice unavailable"
    }
    Box(
        modifier
            .size(size)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(size)) {
            val r = this.size.minDimension / 2f
            val ringColor = if (mode == OrbMode.Disabled) p.ghost else p.accent
            // Soft glow (no gradients beyond the accent's own falloff).
            drawCircle(
                Brush.radialGradient(
                    listOf(ringColor.copy(alpha = if (mode == OrbMode.Listening) 0.30f else 0.14f), ringColor.copy(alpha = 0f)),
                    center = center,
                    radius = r,
                ),
                radius = r,
            )
            drawCircle(p.surface, radius = r * 0.78f)
            val strokeW = r * 0.07f
            if (mode == OrbMode.Processing) {
                drawCircle(ringColor.copy(alpha = 0.25f), radius = r * 0.78f, style = Stroke(strokeW))
                drawArc(
                    ringColor, startAngle = sweep, sweepAngle = 90f, useCenter = false,
                    topLeft = Offset(center.x - r * 0.78f, center.y - r * 0.78f),
                    size = androidx.compose.ui.geometry.Size(r * 1.56f, r * 1.56f),
                    style = Stroke(strokeW),
                )
            } else {
                drawCircle(ringColor, radius = r * 0.78f, style = Stroke(strokeW))
            }
            val coreScale = when (mode) {
                OrbMode.Listening -> 0.30f + 0.22f * lvl
                OrbMode.Disabled -> 0.22f
                else -> 0.26f * breathe
            }
            drawCircle(if (mode == OrbMode.Disabled) p.ghost else p.accent, radius = r * coreScale)
        }
    }
}
