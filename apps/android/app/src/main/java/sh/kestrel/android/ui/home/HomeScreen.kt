package sh.kestrel.android.ui.home

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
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
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import sh.kestrel.android.R
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.ui.Status
import sh.kestrel.android.ui.components.AppIcon
import sh.kestrel.android.ui.components.KIcon
import sh.kestrel.android.ui.components.KIconButton
import sh.kestrel.android.ui.components.KTextField
import sh.kestrel.android.ui.components.KestrelGlyph
import sh.kestrel.android.ui.components.OrbMode
import sh.kestrel.android.ui.components.StatusCard
import sh.kestrel.android.ui.components.VoiceOrb
import sh.kestrel.android.ui.components.kCard
import sh.kestrel.android.ui.components.rememberClock
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette

/** Voice state flattened for the screens. */
data class VoiceUi(val mode: OrbMode, val level: Float, val partial: String)

@Composable
fun HomeScreen(
    dock: List<AppEntry>,
    status: Status?,
    command: String,
    voice: VoiceUi,
    onCommandChange: (String) -> Unit,
    onSubmit: () -> Unit,
    onOrb: () -> Unit,
    onDismissStatus: () -> Unit,
    onLaunch: (AppEntry) -> Unit,
    onUnpin: (AppEntry) -> Unit,
    onOpenDrawer: () -> Unit,
    onOpenGhost: () -> Unit,
    onOpenHistory: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenCar: () -> Unit,
) {
    val p = LocalPalette.current
    val density = LocalDensity.current
    val swipeThreshold = with(density) { 72.dp.toPx() }
    val clock = rememberClock()
    // Short windows (landscape phones, car head units) get a smaller clock so nothing clips.
    val compact = with(density) { LocalWindowInfo.current.containerSize.height.toDp() } < 560.dp

    Box(
        Modifier
            .fillMaxSize()
            .background(p.wall)
            // Subtle depth: the accent bleeds faintly up from the dock, like the desktop's realm glow.
            .drawBehind {
                drawRect(
                    Brush.radialGradient(
                        listOf(p.accent.copy(alpha = 0.07f), p.accent.copy(alpha = 0f)),
                        center = Offset(size.width * 0.5f, size.height * 1.05f),
                        radius = size.maxDimension * 0.7f,
                    ),
                )
            }
            .pointerInput(Unit) {
                var total = 0f
                detectVerticalDragGestures(
                    onDragStart = { total = 0f },
                    onDragEnd = { if (total < -swipeThreshold) onOpenDrawer() },
                    onVerticalDrag = { _, dy -> total += dy },
                )
            },
    ) {
        Column(
            Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .imePadding()
                .padding(horizontal = 20.dp),
        ) {
            // ── Top bar ──
            Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
                KestrelGlyph(18.dp, p.accent)
                Spacer(Modifier.width(10.dp))
                BasicText("KESTREL", style = KType.label.copy(color = p.mute))
                Spacer(Modifier.weight(1f))
                KIconButton(R.drawable.ic_k_car, "Car Mode", onOpenCar)
                KIconButton(R.drawable.ic_k_history, "Command history", onOpenHistory)
                KIconButton(R.drawable.ic_k_tab, "Ghost-Tabs", onOpenGhost)
                KIconButton(R.drawable.ic_k_tune, "Settings", onOpenSettings)
            }

            Spacer(Modifier.weight(1f))

            // ── Editorial clock ──
            Row(verticalAlignment = Alignment.Bottom) {
                BasicText(clock.time, style = KType.clock.copy(color = p.ink, fontSize = if (compact) 60.sp else 96.sp))
                if (clock.amPm != null) {
                    Spacer(Modifier.width(8.dp))
                    BasicText(clock.amPm, style = KType.label.copy(color = p.faint, fontSize = 13.sp), modifier = Modifier.padding(bottom = if (compact) 12.dp else 22.dp))
                }
            }
            BasicText(clock.date, style = KType.body.copy(color = p.mute, fontSize = 17.sp))

            Spacer(Modifier.weight(1.4f).heightIn(min = 8.dp))

            // ── Status of the last command ──
            AnimatedVisibility(status != null, enter = fadeIn() + slideInVertically { it / 3 }, exit = fadeOut()) {
                if (status != null) {
                    StatusCard(status, onDismissStatus, Modifier.padding(bottom = 10.dp))
                }
            }

            // ── Command bar + floating orb ──
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .weight(1f)
                        .heightIn(min = 54.dp)
                        .kCard(radius = 27.dp)
                        .padding(start = 18.dp, end = 6.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        KTextField(
                            value = command,
                            onValueChange = onCommandChange,
                            placeholder = when (voice.mode) {
                                OrbMode.Listening -> voice.partial.ifBlank { "Listening…" }
                                OrbMode.Processing -> "Recognizing…"
                                else -> "Say or type: open camera, car mode…"
                            },
                            imeAction = ImeAction.Go,
                            onSubmit = onSubmit,
                            modifier = Modifier.weight(1f),
                        )
                        if (command.isNotBlank()) {
                            KIconButton(R.drawable.ic_k_send, "Run command", onSubmit, size = 44.dp, tint = p.accent)
                        }
                    }
                }
                Spacer(Modifier.width(10.dp))
                VoiceOrb(voice.mode, voice.level, onOrb, size = 64.dp)
            }

            Spacer(Modifier.height(16.dp))

            // ── Dock ──
            Dock(dock, onLaunch, onUnpin, onOpenDrawer)

            // ── Swipe-up affordance ──
            Column(
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button, onClickLabel = "Open all apps", onClick = onOpenDrawer)
                    .padding(vertical = 10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(Modifier.size(width = 36.dp, height = 4.dp).clip(RoundedCornerShape(2.dp)).background(p.ghost))
                Spacer(Modifier.height(6.dp))
                BasicText("Swipe up for apps", style = KType.small.copy(color = p.faint))
            }
        }

        // Right-edge swipe opens Ghost-Tabs (the button in the top bar does too).
        Box(
            Modifier
                .align(Alignment.CenterEnd)
                .width(22.dp)
                .fillMaxHeight(0.5f)
                .pointerInput(Unit) {
                    var total = 0f
                    detectHorizontalDragGestures(
                        onDragStart = { total = 0f },
                        onDragEnd = { if (total < -swipeThreshold * 0.6f) onOpenGhost() },
                        onHorizontalDrag = { _, dx -> total += dx },
                    )
                },
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Dock(dock: List<AppEntry>, onLaunch: (AppEntry) -> Unit, onUnpin: (AppEntry) -> Unit, onOpenDrawer: () -> Unit) {
    val p = LocalPalette.current
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 84.dp)
            .kCard(radius = 26.dp)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        if (dock.isEmpty()) {
            BasicText(
                "Long-press an app in the drawer to pin it here.",
                style = KType.small.copy(color = p.faint),
                modifier = Modifier.weight(1f).padding(start = 8.dp),
            )
        } else {
            dock.forEach { app ->
                Column(
                    Modifier
                        .widthIn(max = 72.dp)
                        .weight(1f)
                        .clip(RoundedCornerShape(14.dp))
                        .combinedClickable(
                            onClickLabel = "Open ${app.label}",
                            onLongClickLabel = "Unpin ${app.label}",
                            onLongClick = { onUnpin(app) },
                            onClick = { onLaunch(app) },
                        )
                        .padding(vertical = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    AppIcon(app, 46.dp)
                    Spacer(Modifier.height(4.dp))
                    BasicText(app.label, style = KType.small.copy(color = p.mute, fontSize = 11.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        Box(
            Modifier
                .size(56.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(p.raised)
                .clickable(role = Role.Button, onClickLabel = "All apps", onClick = onOpenDrawer),
            contentAlignment = Alignment.Center,
        ) {
            KIcon(R.drawable.ic_k_apps, p.mute, size = 24.dp)
        }
    }
}
