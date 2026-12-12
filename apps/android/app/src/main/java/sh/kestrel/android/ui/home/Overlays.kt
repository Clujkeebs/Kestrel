package sh.kestrel.android.ui.home

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import sh.kestrel.android.R
import sh.kestrel.android.data.HistoryEntry
import sh.kestrel.android.data.Outcome
import sh.kestrel.android.ui.components.KButton
import sh.kestrel.android.ui.components.KIcon
import sh.kestrel.android.ui.components.KIconButton
import sh.kestrel.android.ui.components.SectionLabel
import sh.kestrel.android.ui.components.kCard
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Ghost-Tab side drawer. Honest empty state: the cloud runner that drives Ghost-Tabs isn't here yet. */
@Composable
fun GhostTabDrawer(onClose: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier
            .fillMaxSize()
            .background(p.wall.copy(alpha = 0.55f))
            .clickable(onClickLabel = "Close Ghost-Tabs", onClick = onClose),
        contentAlignment = Alignment.CenterEnd,
    ) {
        Column(
            Modifier
                .fillMaxHeight()
                .widthIn(max = 360.dp)
                .fillMaxWidth(0.86f)
                .background(p.canvas)
                .clickable(enabled = false) {}
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(20.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                SectionLabel("Ghost-Tabs", Modifier.weight(1f))
                KIconButton(R.drawable.ic_k_close, "Close", onClose)
            }
            Spacer(Modifier.weight(1f))
            Box(Modifier.size(56.dp).kCard(radius = 16.dp), contentAlignment = Alignment.Center) {
                KIcon(R.drawable.ic_k_tab, p.faint, size = 26.dp)
            }
            Spacer(Modifier.height(18.dp))
            BasicText("No Ghost-Tabs yet", style = KType.display.copy(color = p.ink))
            Spacer(Modifier.height(10.dp))
            BasicText(
                "Ghost-Tabs are headless browser sessions your Kestrel agent drives on your behalf — " +
                    "logging in, filling forms, watching pages. They arrive with the 24/7 Kestrel Cloud runner. " +
                    "Nothing runs on this phone yet, and nothing is shown here until it does.",
                style = KType.body.copy(color = p.mute),
            )
            Spacer(Modifier.weight(1.4f))
        }
    }
}

@Composable
fun HistorySheet(history: List<HistoryEntry>, onClear: () -> Unit, onRerun: (String) -> Unit, onClose: () -> Unit) {
    val p = LocalPalette.current
    val fmt = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT)
    Column(
        Modifier
            .fillMaxSize()
            .background(p.wall.copy(alpha = 0.97f))
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 16.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
            SectionLabel("Command history · on this device only", Modifier.weight(1f))
            KIconButton(R.drawable.ic_k_close, "Close history", onClose)
        }
        if (history.isEmpty()) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                BasicText("No commands yet. Tap the orb and speak, or type in the command bar.", style = KType.body.copy(color = p.mute))
            }
        } else {
            LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(history) { h ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .kCard(radius = 14.dp)
                            .clickable(onClickLabel = "Run again") { onRerun(h.text) }
                            .padding(14.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        val dot = when (h.outcome) {
                            Outcome.Local -> p.ok
                            Outcome.Cloud -> p.accent
                            Outcome.NoMatch -> p.mute
                            Outcome.Failed -> p.danger
                        }
                        Box(Modifier.padding(top = 7.dp).size(7.dp).clip(CircleShape).background(dot))
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            BasicText("“${h.text}”", style = KType.body.copy(color = p.ink), maxLines = 2, overflow = TextOverflow.Ellipsis)
                            BasicText(h.detail, style = KType.small.copy(color = p.mute), maxLines = 2, overflow = TextOverflow.Ellipsis)
                            BasicText(
                                runCatching { fmt.format(Instant.ofEpochMilli(h.atMillis).atZone(ZoneId.systemDefault())) }.getOrDefault(""),
                                style = KType.small.copy(color = p.faint),
                            )
                        }
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            KButton("Clear history", onClear, modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp))
        }
    }
}
