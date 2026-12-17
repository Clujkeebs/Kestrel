package sh.kestrel.android.ui.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.data.Outcome
import sh.kestrel.android.ui.LocalAppRepository
import sh.kestrel.android.ui.Status
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette

private val glyphHead = PathParser().parsePathString("M12 3.2 13.15 5.6 12 6.7 10.85 5.6Z").toPath()
private val glyphBody = PathParser().parsePathString("M1.4 8.2 12 10.8 22.6 8.2 16.6 12 18 12.3 14.2 13.7 12 21.4 9.8 13.7 6 12.3 7.4 12Z").toPath()

/** The Kestrel mark (same geometry as the desktop's KestrelGlyph.tsx). */
@Composable
fun KestrelGlyph(size: Dp, color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        val s = this.size.minDimension / 24f
        scale(s, s, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            drawPath(glyphHead, color)
            drawPath(glyphBody, color)
        }
    }
}

@Composable
fun KIcon(@DrawableRes res: Int, tint: Color, modifier: Modifier = Modifier, size: Dp = 22.dp) {
    Image(
        painter = painterResource(res),
        contentDescription = null,
        colorFilter = ColorFilter.tint(tint),
        modifier = modifier.size(size),
    )
}

/** Round icon-only button with a minimum 48dp target (76dp+ in Car Mode via [size]). */
@Composable
fun KIconButton(
    @DrawableRes res: Int,
    description: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 48.dp,
    tint: Color = LocalPalette.current.mute,
) {
    val p = LocalPalette.current
    Box(
        modifier
            .size(size)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        KIcon(res, tint, size = (size.value * 0.46f).dp)
    }
}

/** Pill button. [primary] fills with the accent; otherwise a hairline surface button. */
@Composable
fun KButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    primary: Boolean = false,
    @DrawableRes icon: Int? = null,
    minHeight: Dp = 48.dp,
    textStyle: TextStyle = KType.body,
    enabled: Boolean = true,
    horizontalPadding: Dp = 18.dp,
) {
    val p = LocalPalette.current
    val bg = if (primary) p.accent else p.surface
    val fg = if (primary) p.accentInk else p.ink
    Row(
        modifier
            .heightIn(min = minHeight)
            .clip(RoundedCornerShape(14.dp))
            .background(if (enabled) bg else p.surface)
            .border(1.dp, if (primary) Color.Transparent else p.line, RoundedCornerShape(14.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = horizontalPadding, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            KIcon(icon, if (enabled) fg else p.faint, size = (textStyle.fontSize.value * 1.4f).dp)
            Spacer(Modifier.width(if (horizontalPadding < 18.dp) 6.dp else 10.dp))
        }
        BasicText(text, style = textStyle.copy(color = if (enabled) fg else p.faint), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun KToggle(checked: Boolean, onChange: (Boolean) -> Unit, label: String, modifier: Modifier = Modifier, sub: String? = null) {
    val p = LocalPalette.current
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clickable(role = Role.Switch) { onChange(!checked) }
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            BasicText(label, style = KType.body.copy(color = p.ink))
            if (sub != null) BasicText(sub, style = KType.small.copy(color = p.mute))
        }
        Spacer(Modifier.width(16.dp))
        Box(
            Modifier
                .size(width = 46.dp, height = 28.dp)
                .clip(CircleShape)
                .background(if (checked) p.accent else p.raised)
                .border(1.dp, if (checked) Color.Transparent else p.line, CircleShape),
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(
                Modifier
                    .offset(x = if (checked) 21.dp else 3.dp)
                    .size(22.dp)
                    .clip(CircleShape)
                    .background(if (checked) p.accentInk else p.mute),
            )
        }
    }
}

@Composable
fun KTextField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    style: TextStyle = KType.body,
    imeAction: ImeAction = ImeAction.Done,
    keyboardOptions: KeyboardOptions = KeyboardOptions(imeAction = imeAction),
    onSubmit: () -> Unit = {},
    @DrawableRes leading: Int? = null,
) {
    val p = LocalPalette.current
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = style.copy(color = p.ink),
        cursorBrush = SolidColor(p.accent),
        keyboardOptions = keyboardOptions,
        keyboardActions = KeyboardActions(onAny = { onSubmit() }),
        // The whole 48dp row is the touch target, not just the line of text.
        modifier = modifier.heightIn(min = 48.dp),
        decorationBox = { inner ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (leading != null) {
                    KIcon(leading, p.faint, size = 20.dp)
                    Spacer(Modifier.width(10.dp))
                }
                Box(Modifier.weight(1f)) {
                    if (value.isEmpty()) BasicText(placeholder, style = style.copy(color = p.faint), maxLines = 1)
                    inner()
                }
            }
        },
    )
}

/** Hairline surface card: the Android twin of the desktop's glass panels. */
@Composable
fun Modifier.kCard(radius: Dp = 18.dp, raised: Boolean = false): Modifier {
    val p = LocalPalette.current
    val shape = RoundedCornerShape(radius)
    return this
        .clip(shape)
        .background(if (raised) p.raised else p.surface)
        .border(1.dp, p.line, shape)
}

@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    BasicText(text.uppercase(), style = KType.label.copy(color = LocalPalette.current.faint), modifier = modifier)
}

/** App icon, decoded lazily off the main thread; a lettered tile until (or if never) loaded. */
@Composable
fun AppIcon(app: AppEntry, size: Dp, modifier: Modifier = Modifier) {
    val repo = LocalAppRepository.current
    val px = with(LocalDensity.current) { size.roundToPx() }
    val bitmap by produceState<ImageBitmap?>(null, app.key, px) { value = repo?.loadIcon(app, px) }
    val p = LocalPalette.current
    val b = bitmap
    if (b != null) {
        Image(bitmap = b, contentDescription = null, modifier = modifier.size(size))
    } else {
        Box(
            modifier
                .size(size)
                .clip(RoundedCornerShape(size * 0.28f))
                .background(p.raised)
                .border(1.dp, p.line, RoundedCornerShape(size * 0.28f)),
            contentAlignment = Alignment.Center,
        ) {
            BasicText(app.label.take(1).uppercase(), style = KType.title.copy(color = p.mute))
        }
    }
}

@Composable
fun StatusCard(status: Status, onDismiss: () -> Unit, modifier: Modifier = Modifier, large: Boolean = false) {
    val p = LocalPalette.current
    val dot = when (status.outcome) {
        Outcome.Local -> p.ok
        Outcome.Cloud -> p.accent
        Outcome.NoMatch -> p.mute
        Outcome.Failed -> p.danger
    }
    Row(
        modifier
            .fillMaxWidth()
            .kCard(radius = 16.dp)
            .clickable(onClickLabel = "Dismiss", onClick = onDismiss)
            .padding(horizontal = 16.dp, vertical = if (large) 18.dp else 12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            Modifier
                .padding(top = if (large) 9.dp else 7.dp)
                .size(if (large) 10.dp else 7.dp)
                .clip(CircleShape)
                .background(dot),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            BasicText(
                status.title,
                style = (if (large) KType.title else KType.body).copy(color = p.ink),
                maxLines = if (large) 2 else 3,
                overflow = TextOverflow.Ellipsis,
            )
            if (status.body.isNotBlank()) {
                Spacer(Modifier.height(2.dp))
                // Car Mode (large) keeps it to one glanceable line.
                BasicText(
                    status.body,
                    style = if (large) KType.body.copy(color = p.mute, fontSize = 17.sp) else KType.small.copy(color = p.mute),
                    maxLines = if (large) 1 else 4,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
