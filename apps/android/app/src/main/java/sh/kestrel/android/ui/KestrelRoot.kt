package sh.kestrel.android.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import sh.kestrel.android.KestrelApp
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.data.AppsState
import sh.kestrel.android.data.LauncherSettings
import sh.kestrel.android.data.Outcome
import sh.kestrel.android.ui.car.CarModeScreen
import sh.kestrel.android.ui.components.OrbMode
import sh.kestrel.android.ui.drawer.AppDrawer
import sh.kestrel.android.ui.home.GhostTabDrawer
import sh.kestrel.android.ui.home.HistorySheet
import sh.kestrel.android.ui.home.HomeScreen
import sh.kestrel.android.ui.home.VoiceUi
import sh.kestrel.android.ui.settings.SettingsScreen
import sh.kestrel.android.ui.settings.VoiceStatus
import sh.kestrel.android.ui.theme.Accent
import sh.kestrel.android.ui.theme.KestrelTheme
import sh.kestrel.android.voice.VoiceRecognizer
import sh.kestrel.android.voice.VoiceState

/** Single-activity root: state-based navigation between Home, Settings and Car Mode. */
@Composable
fun KestrelRoot(vm: LauncherViewModel) {
    val context = LocalContext.current
    val app = context.applicationContext as KestrelApp
    val lifecycle = LocalLifecycleOwner.current.lifecycle

    val settings by vm.settings.collectAsStateWithLifecycle()
    val appsState by vm.apps.collectAsStateWithLifecycle()
    val screenName by vm.screenName.collectAsStateWithLifecycle()
    val drawerOpen by vm.drawerOpen.collectAsStateWithLifecycle()
    val ghostOpen by vm.ghostOpen.collectAsStateWithLifecycle()
    val historyOpen by vm.historyOpen.collectAsStateWithLifecycle()
    val command by vm.commandText.collectAsStateWithLifecycle()
    val query by vm.drawerQuery.collectAsStateWithLifecycle()
    val driving by vm.driving.collectAsStateWithLifecycle()
    val status by vm.status.collectAsStateWithLifecycle()

    // ── Voice ── created on the main thread, torn down with the composition.
    val recognizer = remember { VoiceRecognizer(context) { text -> vm.setCommandText(text); vm.execute(text) } }
    DisposableEffect(recognizer) { onDispose { recognizer.destroy() } }
    val voiceState by recognizer.state.collectAsStateWithLifecycle()
    LaunchedEffect(voiceState) {
        val s = voiceState
        if (s is VoiceState.Error) {
            vm.showStatus(Outcome.Failed, s.message, "")
            recognizer.clearError()
        }
    }

    var micGranted by remember { mutableStateOf(hasMic(context)) }
    var isDefault by remember { mutableStateOf(SystemIntents.isDefaultLauncher(context)) }
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, e ->
            when (e) {
                Lifecycle.Event.ON_RESUME -> {
                    micGranted = hasMic(context)
                    isDefault = SystemIntents.isDefaultLauncher(context)
                }
                // Never keep the mic open behind another app.
                Lifecycle.Event.ON_STOP -> recognizer.cancel()
                else -> Unit
            }
        }
        lifecycle.addObserver(obs)
        onDispose { lifecycle.removeObserver(obs) }
    }

    val micPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        micGranted = granted
        if (granted) {
            recognizer.start()
        } else {
            vm.showStatus(
                Outcome.Failed,
                "Microphone permission denied",
                "Voice is off — you can still type commands. To turn it on, open Settings > Voice.",
            )
        }
    }

    val onOrb: () -> Unit = {
        when (voiceState) {
            is VoiceState.Listening -> recognizer.stop()
            VoiceState.Processing -> recognizer.cancel()
            is VoiceState.Unavailable -> vm.showStatus(Outcome.Failed, "Voice isn't available", VoiceRecognizer.NO_RECOGNIZER)
            else -> if (hasMic(context)) recognizer.start() else micPermission.launch(Manifest.permission.RECORD_AUDIO)
        }
    }
    val voiceUi = when (val s = voiceState) {
        is VoiceState.Listening -> VoiceUi(OrbMode.Listening, s.level, s.partial)
        VoiceState.Processing -> VoiceUi(OrbMode.Processing, 0f, "")
        is VoiceState.Unavailable -> VoiceUi(OrbMode.Disabled, 0f, "")
        else -> VoiceUi(OrbMode.Idle, 0f, "")
    }

    // ── Effects that need an Activity context ──
    LaunchedEffect(vm) {
        vm.effects.collect { effect ->
            val error = when (effect) {
                is Effect.Launch -> SystemIntents.launchApp(context, effect.app).also { if (it == null) vm.setDrawer(false) }
                Effect.OpenMaps -> SystemIntents.openMaps(context)
                Effect.OpenMusic -> SystemIntents.openMusic(context)
            }
            if (error != null) {
                vm.reportEffectFailure(error)
                if (effect is Effect.Launch) app.apps.refresh()
            }
        }
    }

    val s = settings
    val screen = Screen.entries.firstOrNull { it.name == screenName }
    val night = screen == Screen.Car && s?.carNightMode == true

    CompositionLocalProvider(LocalAppRepository provides app.apps) {
        KestrelTheme(accent = s?.accent ?: Accent.SignalOrange, night = night) {
            // A launcher must never finish on Back: this lowest-priority handler swallows it.
            BackHandler(enabled = true) {}

            if (s == null || screen == null) {
                // First DataStore read (a few ms). Plain wall, never a flash of the wrong screen.
                Box(Modifier.fillMaxSize().background(Color(0xFF070709)))
            } else {
                Screens(
                    vm, s, screen, appsState, status, command, query, driving, drawerOpen, ghostOpen, historyOpen,
                    night, voiceUi, onOrb, micGranted, isDefault, recognizer, app, context,
                ) { micPermission.launch(Manifest.permission.RECORD_AUDIO) }
            }
        }
    }
}

@Composable
private fun Screens(
    vm: LauncherViewModel,
    s: LauncherSettings,
    screen: Screen,
    appsState: AppsState,
    status: Status?,
    command: String,
    query: String,
    driving: Boolean,
    drawerOpen: Boolean,
    ghostOpen: Boolean,
    historyOpen: Boolean,
    night: Boolean,
    voiceUi: VoiceUi,
    onOrb: () -> Unit,
    micGranted: Boolean,
    isDefault: Boolean,
    recognizer: VoiceRecognizer,
    app: KestrelApp,
    context: android.content.Context,
    requestMic: () -> Unit,
) {
    val readyApps = (appsState as? AppsState.Ready)?.apps.orEmpty()
    val byKey = remember(readyApps) { readyApps.associateBy { it.key } }
    // Pinned apps that were uninstalled simply drop out of the dock.
    val dock: List<AppEntry> = remember(s.dock, byKey) { s.dock.mapNotNull { byKey[it] } }

    when (screen) {
        Screen.Home -> Box(Modifier.fillMaxSize()) {
            HomeScreen(
                dock = dock,
                status = status,
                command = command,
                voice = voiceUi,
                onCommandChange = vm::setCommandText,
                onSubmit = { vm.execute(command) },
                onOrb = onOrb,
                onDismissStatus = vm::dismissStatus,
                onLaunch = vm::launch,
                onUnpin = { vm.toggleDock(it) },
                onOpenDrawer = { vm.setDrawer(true) },
                onOpenGhost = { vm.setGhost(true) },
                onOpenHistory = { vm.setHistory(true) },
                onOpenSettings = { vm.navigate(Screen.Settings) },
                onOpenCar = { vm.navigate(Screen.Car) },
            )
            AnimatedVisibility(drawerOpen, enter = fadeIn() + slideInVertically { it / 4 }, exit = fadeOut() + slideOutVertically { it / 4 }) {
                BackHandler { vm.setDrawer(false) }
                AppDrawer(
                    state = appsState,
                    query = query,
                    dockKeys = s.dock,
                    onQuery = vm::setDrawerQuery,
                    onLaunch = vm::launch,
                    onTogglePin = { vm.toggleDock(it) },
                    onAppInfo = { a ->
                        SystemIntents.openAppDetails(context, a.packageName)?.let { vm.reportEffectFailure(it) }
                    },
                    onRetry = { app.apps.refresh() },
                    onClose = { vm.setDrawer(false) },
                )
            }
            AnimatedVisibility(ghostOpen, enter = fadeIn() + slideInHorizontally { it / 3 }, exit = fadeOut() + slideOutHorizontally { it / 3 }) {
                BackHandler { vm.setGhost(false) }
                GhostTabDrawer(onClose = { vm.setGhost(false) })
            }
            AnimatedVisibility(historyOpen, enter = fadeIn(), exit = fadeOut()) {
                BackHandler { vm.setHistory(false) }
                HistorySheet(
                    history = s.history,
                    onClear = { vm.clearHistory() },
                    onRerun = { t -> vm.setHistory(false); vm.execute(t) },
                    onClose = { vm.setHistory(false) },
                )
            }
        }

        Screen.Settings -> {
            BackHandler { vm.navigate(Screen.Home) }
            SettingsScreen(
                settings = s,
                isDefaultLauncher = isDefault,
                voice = VoiceStatus(micGranted, recognizer.isAvailable),
                onAccent = { vm.setAccent(it) },
                onGatewayUrl = { vm.setGatewayUrl(it) },
                onMetalSignIn = { u, pw, create -> vm.signInMetal(u, pw, create) },
                onMetalSignOut = { vm.signOutMetal() },
                onStartInCar = { vm.setStartInCarMode(it) },
                onCarNight = { vm.setCarNightMode(it) },
                onSetDefaultLauncher = {
                    SystemIntents.openHomeSettings(context)?.let { vm.reportEffectFailure(it) }
                },
                onRequestMic = requestMic,
                onOpenAppSettings = {
                    SystemIntents.openAppDetails(context, context.packageName)?.let { vm.reportEffectFailure(it) }
                },
                onClearHistory = { vm.clearHistory() },
                onBack = { vm.navigate(Screen.Home) },
            )
        }

        Screen.Car -> {
            // Back leaves Car Mode only when parked; while driving it's a no-op so a stray
            // touch can't dump the driver onto a dense screen. "Exit Car Mode" always works.
            BackHandler(enabled = !driving) { vm.navigate(Screen.Home) }
            CarModeScreen(
                status = status,
                voice = voiceUi,
                driving = driving,
                night = night,
                command = command,
                onCommandChange = vm::setCommandText,
                onSubmit = { vm.execute(command) },
                onOrb = onOrb,
                onDismissStatus = vm::dismissStatus,
                onOpenMaps = { SystemIntents.openMaps(context)?.let { vm.reportEffectFailure(it) } },
                onOpenMusic = { SystemIntents.openMusic(context)?.let { vm.reportEffectFailure(it) } },
                onToggleNight = { vm.setCarNightMode(!s.carNightMode) },
                onToggleDriving = { vm.setDriving(!driving) },
                onExit = { vm.navigate(Screen.Home) },
            )
        }
    }
}

private fun hasMic(context: android.content.Context) =
    ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
