package sh.kestrel.android.ui.drawer

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import sh.kestrel.android.R
import sh.kestrel.android.command.FuzzyMatcher
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.data.AppsState
import sh.kestrel.android.ui.DOCK_MAX
import sh.kestrel.android.ui.components.AppIcon
import sh.kestrel.android.ui.components.KButton
import sh.kestrel.android.ui.components.KIconButton
import sh.kestrel.android.ui.components.KTextField
import sh.kestrel.android.ui.components.SectionLabel
import sh.kestrel.android.ui.components.kCard
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette

/** A drawer grid row. Header keys are positional so odd collation orders can never collide. */
internal sealed interface DrawerRow {
    val key: String
    data class Header(val letter: String, val ordinal: Int) : DrawerRow { override val key get() = "h:$ordinal" }
    data class App(val app: AppEntry) : DrawerRow { override val key get() = "a:${app.key}" }
}

/** Alphabetical list with letter headers, or ranked fuzzy results while searching. */
internal fun drawerRows(apps: List<AppEntry>, query: String): List<DrawerRow> {
    if (query.isNotBlank()) return FuzzyMatcher.rank(query, apps, threshold = 0.55) { it.label }.map { DrawerRow.App(it.item) }
    val rows = ArrayList<DrawerRow>(apps.size + 30)
    var last: String? = null
    for (a in apps) {
        val first = FuzzyMatcher.normalize(a.label).firstOrNull()
        val letter = when {
            first == null -> "#"
            first.isLetter() -> first.uppercase()
            else -> "#"
        }
        if (letter != last) {
            rows += DrawerRow.Header(letter, rows.size)
            last = letter
        }
        rows += DrawerRow.App(a)
    }
    return rows
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun AppDrawer(
    state: AppsState,
    query: String,
    dockKeys: List<String>,
    onQuery: (String) -> Unit,
    onLaunch: (AppEntry) -> Unit,
    onTogglePin: (AppEntry) -> Unit,
    onAppInfo: (AppEntry) -> Unit,
    onRetry: () -> Unit,
    onClose: () -> Unit,
) {
    val p = LocalPalette.current
    val focus = LocalFocusManager.current
    val closeThreshold = with(LocalDensity.current) { 90.dp.toPx() }
    var menuFor by rememberSaveable { mutableStateOf<String?>(null) }

    Column(
        Modifier
            .fillMaxSize()
            .background(p.wall.copy(alpha = 0.97f))
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding()
            .padding(horizontal = 16.dp),
    ) {
        // Header: drag down here to close.
        Row(
            Modifier
                .fillMaxWidth()
                .height(56.dp)
                .pointerInput(Unit) {
                    var total = 0f
                    detectVerticalDragGestures(
                        onDragStart = { total = 0f },
                        onDragEnd = { if (total > closeThreshold) onClose() },
                        onVerticalDrag = { _, dy -> total += dy },
                    )
                },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SectionLabel("All apps", Modifier.weight(1f))
            KIconButton(R.drawable.ic_k_close, "Close app drawer", onClose)
        }

        Box(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 50.dp)
                .kCard(radius = 25.dp)
                .padding(horizontal = 16.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            KTextField(
                value = query,
                onValueChange = onQuery,
                placeholder = "Search apps",
                leading = R.drawable.ic_k_search,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go, capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                onSubmit = {
                    val ready = state as? AppsState.Ready
                    val top = ready?.let { drawerRows(it.apps, query).firstNotNullOfOrNull { r -> (r as? DrawerRow.App)?.app } }
                    if (top != null) onLaunch(top)
                    focus.clearFocus()
                },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        Spacer(Modifier.height(12.dp))

        when (state) {
            AppsState.Loading -> Empty("Reading installed apps…")
            is AppsState.Failed -> Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                BasicText("Couldn't read installed apps", style = KType.title.copy(color = p.ink))
                Spacer(Modifier.height(4.dp))
                BasicText(state.message, style = KType.small.copy(color = p.mute), modifier = Modifier.padding(bottom = 16.dp))
                KButton("Try again", onRetry)
            }
            is AppsState.Ready -> {
                val rows = remember(state.apps, query) { drawerRows(state.apps, query) }
                when {
                    state.apps.isEmpty() -> Empty("No launchable apps found on this device.")
                    rows.isEmpty() -> Empty("No app matches \"${query.trim()}\".")
                    else -> LazyVerticalGrid(
                        columns = GridCells.Adaptive(minSize = 82.dp),
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        items(rows, key = { it.key }, span = { if (it is DrawerRow.Header) GridItemSpan(maxLineSpan) else GridItemSpan(1) }) { row ->
                            if (row is DrawerRow.Header) {
                                SectionLabel(row.letter, Modifier.padding(start = 8.dp, top = 12.dp, bottom = 2.dp))
                            } else {
                                val app = (row as DrawerRow.App).app
                                val pinned = app.key in dockKeys
                                Box {
                                    Column(
                                        Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(16.dp))
                                            .combinedClickable(
                                                onClickLabel = "Open ${app.label}",
                                                onLongClickLabel = "More options",
                                                onLongClick = { menuFor = app.key },
                                                onClick = { onLaunch(app) },
                                            )
                                            .padding(vertical = 10.dp, horizontal = 4.dp),
                                        horizontalAlignment = Alignment.CenterHorizontally,
                                    ) {
                                        AppIcon(app, 52.dp)
                                        Spacer(Modifier.height(6.dp))
                                        BasicText(
                                            app.label,
                                            style = KType.small.copy(color = p.ink, fontSize = 12.sp, textAlign = TextAlign.Center),
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    if (pinned) {
                                        Box(
                                            Modifier
                                                .align(Alignment.TopEnd)
                                                .padding(8.dp)
                                                .width(6.dp)
                                                .height(6.dp)
                                                .clip(RoundedCornerShape(3.dp))
                                                .background(p.accent),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                // Long-press menu as a bottom card (no popups to mis-position on odd screens).
                val target = menuFor?.let { k -> state.apps.firstOrNull { it.key == k } }
                if (target != null) {
                    AppMenu(
                        app = target,
                        pinned = target.key in dockKeys,
                        dockFull = dockKeys.size >= DOCK_MAX,
                        onTogglePin = { onTogglePin(target); menuFor = null },
                        onInfo = { onAppInfo(target); menuFor = null },
                        onDismiss = { menuFor = null },
                    )
                }
            }
        }
    }
}

@Composable
private fun Empty(text: String) {
    val p = LocalPalette.current
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        BasicText(text, style = KType.body.copy(color = p.mute, textAlign = TextAlign.Center))
    }
}

@Composable
private fun AppMenu(app: AppEntry, pinned: Boolean, dockFull: Boolean, onTogglePin: () -> Unit, onInfo: () -> Unit, onDismiss: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier
            .fillMaxSize()
            .background(p.wall.copy(alpha = 0.6f))
            .clickable(onClickLabel = "Dismiss", onClick = onDismiss),
        contentAlignment = Alignment.BottomCenter,
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(bottom = 16.dp)
                .kCard(radius = 22.dp, raised = true)
                .clickable(enabled = false) {}
                .padding(18.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                AppIcon(app, 40.dp)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    BasicText(app.label, style = KType.title.copy(color = p.ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    BasicText(app.packageName, style = KType.small.copy(color = p.faint), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.height(16.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                KButton(
                    text = when {
                        pinned -> "Unpin from dock"
                        dockFull -> "Dock full ($DOCK_MAX)"
                        else -> "Pin to dock"
                    },
                    onClick = onTogglePin,
                    primary = !pinned && !dockFull,
                    enabled = pinned || !dockFull,
                    modifier = Modifier.weight(1f),
                )
                KButton("App info", onInfo, modifier = Modifier.weight(1f))
            }
            Spacer(Modifier.height(8.dp))
            KButton("Cancel", onDismiss, modifier = Modifier.fillMaxWidth())
        }
    }
}
