package sh.kestrel.android.ui.car

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ActivityInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import sh.kestrel.android.R
import sh.kestrel.android.ui.Status
import sh.kestrel.android.ui.components.KButton
import sh.kestrel.android.ui.components.KTextField
import sh.kestrel.android.ui.components.OrbMode
import sh.kestrel.android.ui.components.SectionLabel
import sh.kestrel.android.ui.components.StatusCard
import sh.kestrel.android.ui.components.VoiceOrb
import sh.kestrel.android.ui.components.kCard
import sh.kestrel.android.ui.components.rememberClock
import sh.kestrel.android.ui.home.VoiceUi
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette

/** Car Mode never offers a touch target smaller than this. */
val CAR_MIN_TARGET: Dp = 76.dp

/*
 * ── Driving safety ────────────────────────────────────────────────────────────────────────────
 * Car Mode has two states:
 *   Driving (default every time Car Mode starts): voice + big buttons only. No text entry, no app
 *     drawer, no settings, no history list — nothing that needs more than a glance. The status
 *     line is one short sentence in large type.
 *   Parked: the command bar accepts typing again.
 *
 * Speed gating (planned, not implemented in Tier 1 — no location permission is requested):
 *   - Request ACCESS_FINE_LOCATION only when the user enables "Lock while moving".
 *   - Observe LocationManager / GNSS updates (no Play Services FusedLocation) at ~1 Hz while Car Mode is
 *     visible; use Location.speed when hasSpeed(), else derive from successive fixes.
 *   - Enter Driving when speed > 8 km/h for 3 s; allow Parked only after speed < 3 km/h for 5 s.
 *     The hysteresis stops GPS jitter at traffic lights from toggling the UI.
 *   - While moving, the Parked toggle is disabled with the reason shown; with no fix, stay in the
 *     last safe state (Driving).
 * Until then the user flips the state manually, and it always resets to Driving on entry.
 * ──────────────────────────────────────────────────────────────────────────────────────────────
 */
@Composable
fun CarModeScreen(
    status: Status?,
    voice: VoiceUi,
    driving: Boolean,
    night: Boolean,
    command: String,
    onCommandChange: (String) -> Unit,
    onSubmit: () -> Unit,
    onOrb: () -> Unit,
    onDismissStatus: () -> Unit,
    onOpenMaps: () -> Unit,
    onOpenMusic: () -> Unit,
    onToggleNight: () -> Unit,
    onToggleDriving: () -> Unit,
    onExit: () -> Unit,
) {
    CarWindowEffects()
    val p = LocalPalette.current
    val clock = rememberClock()

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(p.wall)
            .safeDrawingPadding()
            .padding(16.dp),
    ) {
        val landscape = maxWidth >= maxHeight
        // "Roomy" = a landscape head unit tall enough for the fixed split layout with every
        // button at full size. Anything smaller (portrait screens, short landscape phones) gets
        // the same content at natural size in scrolling columns, so nothing is ever squashed to
        // zero height or clipped — touch targets never shrink below CAR_MIN_TARGET.
        val roomy = landscape && maxHeight >= 420.dp
        val orbSize = if (roomy) (maxHeight - 336.dp).coerceIn(CAR_MIN_TARGET, 128.dp) else 96.dp
        val clockSize = if (roomy && maxHeight >= 480.dp) 64.sp else 48.sp

        val mapPanel: @Composable (Modifier) -> Unit = { m ->
            Column(m.kCard(radius = 28.dp).padding(24.dp)) {
                SectionLabel("Navigation")
                Spacer(Modifier.height(8.dp))
                BasicText("Maps", style = KType.display.copy(color = p.ink, fontSize = 44.sp))
                Spacer(Modifier.height(6.dp))
                BasicText(
                    "Opens your navigation app full-screen. Kestrel's own map surface comes later.",
                    style = KType.body.copy(color = p.mute, fontSize = 18.sp, lineHeight = 24.sp),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (roomy) Spacer(Modifier.weight(1f)) else Spacer(Modifier.height(16.dp))
                if (status != null) {
                    StatusCard(status, onDismissStatus, large = true, modifier = Modifier.padding(bottom = 14.dp))
                }
                if (!driving) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = CAR_MIN_TARGET)
                            .kCard(radius = 20.dp, raised = true)
                            .padding(horizontal = 20.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        KTextField(
                            value = command,
                            onValueChange = onCommandChange,
                            placeholder = "Parked: type a command",
                            style = KType.title,
                            imeAction = ImeAction.Go,
                            onSubmit = onSubmit,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    Spacer(Modifier.height(14.dp))
                }
                KButton(
                    "Open Maps", onOpenMaps, primary = true, icon = R.drawable.ic_k_navigation,
                    minHeight = 96.dp, textStyle = KType.title.copy(fontSize = 26.sp), modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        val controls: @Composable ColumnScope.() -> Unit = {
            BasicText(clock.time, style = KType.clock.copy(color = p.ink, fontSize = clockSize))
            BasicText(
                when (voice.mode) {
                    OrbMode.Listening -> voice.partial.ifBlank { "Listening…" }
                    OrbMode.Processing -> "Recognizing…"
                    else -> if (driving) "Driving · tap the orb and speak" else "Parked"
                },
                style = KType.body.copy(color = p.mute, fontSize = 18.sp),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (roomy) Spacer(Modifier.weight(1f)) else Spacer(Modifier.height(12.dp))
            VoiceOrb(voice.mode, voice.level, onOrb, size = orbSize)
            if (roomy) Spacer(Modifier.weight(1f)) else Spacer(Modifier.height(12.dp))
            CarButton("Media", R.drawable.ic_k_music, onOpenMusic)
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                CarButton(if (night) "Day" else "Night", R.drawable.ic_k_moon, onToggleNight, Modifier.weight(1f), half = true)
                CarButton(if (driving) "Driving" else "Parked", R.drawable.ic_k_car, onToggleDriving, Modifier.weight(1f), highlighted = !driving, half = true)
            }
            Spacer(Modifier.height(12.dp))
            CarButton("Exit Car Mode", R.drawable.ic_k_exit, onExit)
        }

        when {
            roomy -> Row(Modifier.fillMaxSize()) {
                mapPanel(Modifier.weight(0.65f).fillMaxHeight())
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(0.35f).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally, content = controls)
            }
            landscape -> Row(Modifier.fillMaxSize()) {
                Column(Modifier.weight(0.6f).fillMaxHeight().verticalScroll(rememberScrollState())) {
                    mapPanel(Modifier.fillMaxWidth())
                }
                Spacer(Modifier.width(16.dp))
                Column(
                    Modifier.weight(0.4f).fillMaxHeight().verticalScroll(rememberScrollState()),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    content = controls,
                )
            }
            // Portrait head unit, or a phone that won't rotate: one scrolling stack.
            else -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
                mapPanel(Modifier.fillMaxWidth())
                Spacer(Modifier.height(16.dp))
                controls()
            }
        }
    }
}

@Composable
private fun CarButton(
    text: String,
    icon: Int,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    highlighted: Boolean = false,
    half: Boolean = false,
) {
    KButton(
        text, onClick, icon = icon, primary = highlighted,
        minHeight = CAR_MIN_TARGET, textStyle = KType.title.copy(fontSize = if (half) 19.sp else 22.sp),
        horizontalPadding = if (half) 10.dp else 18.dp,
        modifier = modifier.fillMaxWidth(),
    )
}

/** Immersive full screen, landscape-first, screen kept on — undone when Car Mode closes. */
@Composable
private fun CarWindowEffects() {
    val activity = LocalContext.current.findActivity()
    val view = LocalView.current
    DisposableEffect(activity) {
        if (activity == null) return@DisposableEffect onDispose {}
        val window = activity.window
        val controller = WindowCompat.getInsetsController(window, view)
        val previousOrientation = activity.requestedOrientation
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        view.keepScreenOn = true
        onDispose {
            controller.show(WindowInsetsCompat.Type.systemBars())
            activity.requestedOrientation = previousOrientation
            view.keepScreenOn = false
        }
    }
}

private fun Context.findActivity(): Activity? {
    var c: Context? = this
    while (c is ContextWrapper) {
        if (c is Activity) return c
        c = c.baseContext
    }
    return null
}
