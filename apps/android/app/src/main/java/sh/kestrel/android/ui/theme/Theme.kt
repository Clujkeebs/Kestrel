package sh.kestrel.android.ui.theme

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/**
 * "Tactile Obsidian & Living Ink" — mirrors apps/shell/src/styles/obsidian.css.
 * Monochrome canvas plus exactly one user-tunable accent.
 */
enum class Accent(val id: String, val label: String, val color: Color) {
    SignalOrange("signal-orange", "Signal Orange", Color(0xFFFF5500)),
    AcidLime("acid-lime", "Acid Lime", Color(0xFFCCFF00)),
    ArchivalBone("archival-bone", "Archival Bone", Color(0xFFE9E4D8)),
    Ember("ember", "Ember", Color(0xFFFF3B30)),
    Glacier("glacier", "Glacier", Color(0xFF7FE7FF));

    companion object {
        fun fromId(id: String?): Accent = entries.firstOrNull { it.id == id } ?: SignalOrange
    }
}

@Immutable
data class KestrelPalette(
    val wall: Color,
    val canvas: Color,
    val surface: Color,
    val raised: Color,
    val line: Color,
    val ink: Color,
    val mute: Color,
    val faint: Color,
    val ghost: Color,
    val danger: Color,
    val ok: Color,
    /** The single accent. Everything accent-coloured reads this value only. */
    val accent: Color,
    /** Text/icons drawn on top of [accent]. */
    val accentInk: Color,
) {
    companion object {
        fun obsidian(accent: Color) = KestrelPalette(
            wall = Color(0xFF070709),
            canvas = Color(0xFF0A0A0C),
            surface = Color(0xFF121216),
            raised = Color(0xFF18181D),
            line = Color(0xFF1F1F28),
            ink = Color(0xFFECECEF),
            mute = Color(0xFF9A9AA6),
            faint = Color(0xFF5D5D69),
            ghost = Color(0xFF3A3A44),
            danger = Color(0xFFFF453A),
            ok = Color(0xFF3DDC97),
            accent = accent,
            accentInk = Color(0xFF0A0A0C), // every offered accent is light enough for dark ink
        )

        /**
         * Night-drive variant: dim red ink on pure black. Red preserves dark adaptation and
         * keeps cabin glare down; every role collapses onto one hue so nothing competes.
         */
        val nightRed = KestrelPalette(
            wall = Color(0xFF000000),
            canvas = Color(0xFF000000),
            surface = Color(0xFF0B0202),
            raised = Color(0xFF120303),
            line = Color(0xFF2A0806),
            ink = Color(0xFFC8321F),
            mute = Color(0xFF8E2416),
            faint = Color(0xFF5A170E),
            ghost = Color(0xFF3A0F09),
            danger = Color(0xFFE0402A),
            ok = Color(0xFFA12A1A),
            accent = Color(0xFFB02A18),
            accentInk = Color(0xFF000000),
        )
    }
}

val LocalPalette = staticCompositionLocalOf { KestrelPalette.obsidian(Accent.SignalOrange.color) }

/** Thin editorial display + clean UI sans. System families until Kestrel Sans ships as TTF. */
object KType {
    val clock = TextStyle(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Thin, fontSize = 96.sp, letterSpacing = (-2).sp)
    val display = TextStyle(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Light, fontSize = 34.sp, letterSpacing = (-0.5).sp)
    val title = TextStyle(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Medium, fontSize = 20.sp)
    val body = TextStyle(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Normal, fontSize = 15.sp, lineHeight = 21.sp)
    val small = TextStyle(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Normal, fontSize = 13.sp, lineHeight = 18.sp)
    val label = TextStyle(fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium, fontSize = 11.sp, letterSpacing = 1.6.sp)
}

@Composable
fun KestrelTheme(accent: Accent, night: Boolean = false, content: @Composable () -> Unit) {
    // Accent changes glide like the desktop's 600ms --k-accent transition.
    val animatedAccent by animateColorAsState(accent.color, tween(600), label = "accent")
    val palette = if (night) KestrelPalette.nightRed else KestrelPalette.obsidian(animatedAccent)
    CompositionLocalProvider(
        LocalPalette provides palette,
        LocalTextSelectionColors provides TextSelectionColors(palette.accent, palette.accent.copy(alpha = 0.3f)),
        content = content,
    )
}
