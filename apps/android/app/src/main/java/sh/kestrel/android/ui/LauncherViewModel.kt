package sh.kestrel.android.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import sh.kestrel.android.metal.MetalClient
import sh.kestrel.android.metal.TokenVault
import sh.kestrel.android.KestrelApp
import sh.kestrel.android.command.Command
import sh.kestrel.android.command.CommandParser
import sh.kestrel.android.command.FuzzyMatcher
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.data.AppsState
import sh.kestrel.android.data.HistoryEntry
import sh.kestrel.android.data.LauncherSettings
import sh.kestrel.android.data.Outcome
import sh.kestrel.android.ui.theme.Accent

enum class Screen { Home, Settings, Car }

/** The honest answer for anything that isn't a local command. */
const val CLOUD_NOT_CONNECTED = "Connect your Kestrel Metal in Settings to send this to your agents."

data class Status(val outcome: Outcome, val title: String, val body: String, val stamp: Long = System.nanoTime())

/** Things only the Activity can do (start other apps / system screens). */
sealed interface Effect {
    data class Launch(val app: AppEntry) : Effect
    data object OpenMaps : Effect
    data object OpenMusic : Effect
}

const val DOCK_MAX = 5

class LauncherViewModel(application: Application, private val saved: SavedStateHandle) : AndroidViewModel(application) {

    private val container = application as KestrelApp
    private val settingsRepo = container.settings
    private val appRepo = container.apps

    val apps: StateFlow<AppsState> = appRepo.state

    /** null until DataStore has delivered its first value. */
    val settings: StateFlow<LauncherSettings?> = settingsRepo.settings
        .stateIn(viewModelScope, SharingStarted.Eagerly, null)

    // ── Navigation + overlay state: SavedStateHandle so it survives process death. ──
    /** "" = not decided yet (waiting for the start-in-Car-Mode setting on a cold start). */
    val screenName: StateFlow<String> = saved.getStateFlow(K_SCREEN, "")
    val drawerOpen: StateFlow<Boolean> = saved.getStateFlow(K_DRAWER, false)
    val ghostOpen: StateFlow<Boolean> = saved.getStateFlow(K_GHOST, false)
    val historyOpen: StateFlow<Boolean> = saved.getStateFlow(K_HISTORY, false)
    val commandText: StateFlow<String> = saved.getStateFlow(K_COMMAND, "")
    val drawerQuery: StateFlow<String> = saved.getStateFlow(K_QUERY, "")
    /** Car Mode safety state. Defaults to driving every time Car Mode is entered. */
    val driving: StateFlow<Boolean> = saved.getStateFlow(K_DRIVING, true)

    private val _status = MutableStateFlow<Status?>(null)
    val status: StateFlow<Status?> = _status.asStateFlow()

    private val effectChannel = Channel<Effect>(Channel.BUFFERED)
    val effects = effectChannel.receiveAsFlow()

    init {
        if (saved.get<String>(K_SCREEN).isNullOrEmpty()) {
            viewModelScope.launch {
                val s = settings.filterNotNull().first()
                if (saved.get<String>(K_SCREEN).isNullOrEmpty()) {
                    navigate(if (s.startInCarMode) Screen.Car else Screen.Home)
                }
            }
        }
    }

    val screen: Screen? get() = screenName.value.takeIf { it.isNotEmpty() }?.let { n -> Screen.entries.firstOrNull { it.name == n } }

    fun navigate(to: Screen) {
        if (to == Screen.Car && screen != Screen.Car) saved[K_DRIVING] = true
        saved[K_SCREEN] = to.name
        closeOverlays()
    }

    /** HOME pressed while we're already in front: back to the configured start screen. */
    fun onHomePressed() {
        val startCar = settings.value?.startInCarMode == true
        navigate(if (startCar) Screen.Car else Screen.Home)
        saved[K_QUERY] = ""
    }

    fun setDrawer(open: Boolean) {
        saved[K_DRAWER] = open
        if (open) saved[K_GHOST] = false else saved[K_QUERY] = ""
    }

    fun setGhost(open: Boolean) {
        saved[K_GHOST] = open
        if (open) saved[K_DRAWER] = false
    }

    fun setHistory(open: Boolean) {
        saved[K_HISTORY] = open
    }

    fun closeOverlays() {
        saved[K_DRAWER] = false
        saved[K_GHOST] = false
        saved[K_HISTORY] = false
    }

    fun setCommandText(t: String) {
        saved[K_COMMAND] = t
    }

    fun setDrawerQuery(q: String) {
        saved[K_QUERY] = q
    }

    fun setDriving(on: Boolean) {
        saved[K_DRIVING] = on
    }

    fun dismissStatus() {
        _status.value = null
    }

    fun showStatus(outcome: Outcome, title: String, body: String) {
        _status.value = Status(outcome, title, body)
    }

    fun setAccent(a: Accent) = viewModelScope.launch { settingsRepo.setAccent(a) }
    fun setGatewayUrl(u: String) = viewModelScope.launch { settingsRepo.setGatewayUrl(u) }

    /** Sign in to your Kestrel; only the session (sealed by the Keystore) is stored, never the password. */
    fun signInMetal(username: String, password: String, create: Boolean) = viewModelScope.launch {
        val url = settings.value?.gatewayUrl.orEmpty()
        showStatus(Outcome.Cloud, if (create) "Creating your account…" else "Signing in…", url)
        val (session, err) = withContext(Dispatchers.IO) { MetalClient.login(url, username, password, create) }
        if (session == null) {
            showStatus(Outcome.Failed, "Couldn't sign in", err.orEmpty())
            return@launch
        }
        val sealed = withContext(Dispatchers.Default) { runCatching { TokenVault.seal(session) }.getOrDefault("") }
        settingsRepo.setMetalTokenSealed(sealed)
        if (sealed.isEmpty()) showStatus(Outcome.Failed, "Couldn't secure your session", "This device's keystore refused it.")
        else showStatus(Outcome.Local, "Signed in as ${username.trim()}", "Commands that aren't local now go to your Kestrel.")
    }

    fun signOutMetal() = viewModelScope.launch { settingsRepo.setMetalTokenSealed("") }
    fun setStartInCarMode(on: Boolean) = viewModelScope.launch { settingsRepo.setStartInCarMode(on) }
    fun setCarNightMode(on: Boolean) = viewModelScope.launch { settingsRepo.setCarNightMode(on) }
    fun clearHistory() = viewModelScope.launch { settingsRepo.clearHistory() }

    fun toggleDock(app: AppEntry) = viewModelScope.launch {
        val pinned = settings.value?.dock?.contains(app.key) == true
        val ok = settingsRepo.toggleDock(app.key, DOCK_MAX)
        when {
            !ok -> showStatus(Outcome.Failed, "Dock is full", "The dock holds $DOCK_MAX apps. Unpin one first (long-press it).")
            pinned -> showStatus(Outcome.Local, "Unpinned ${app.label}", "Removed from the dock.")
            else -> showStatus(Outcome.Local, "Pinned ${app.label}", "Added to the dock.")
        }
    }

    fun launch(app: AppEntry) {
        effectChannel.trySend(Effect.Launch(app))
    }

    /** Called by the Activity when an [Effect] could not be carried out. */
    fun reportEffectFailure(reason: String) {
        // The reason itself is the headline: in Car Mode only the headline is shown.
        showStatus(Outcome.Failed, reason, "")
    }

    /** Runs a typed or spoken command. Local commands work fully offline. */
    fun execute(raw: String) {
        val text = raw.trim()
        if (text.isEmpty()) return
        saved[K_COMMAND] = ""
        val inCar = screen == Screen.Car
        val lockedForDriving = inCar && driving.value

        when (val cmd = CommandParser.parse(text)) {
            Command.Empty -> return
            is Command.OpenApp -> openApp(text, cmd.query)
            Command.CarMode -> {
                navigate(Screen.Car)
                record(text, Outcome.Local, "Car Mode", "Voice and big buttons only while driving.")
            }
            Command.ExitCarMode -> {
                if (inCar) {
                    navigate(Screen.Home)
                    record(text, Outcome.Local, "Left Car Mode", "Back to the home screen.")
                } else {
                    record(text, Outcome.NoMatch, "Car Mode isn't on", "Say \"car mode\" to start it.")
                }
            }
            Command.Settings -> {
                if (lockedForDriving) {
                    record(text, Outcome.Failed, "Locked while driving", "Settings open when you switch Car Mode to Parked.")
                } else {
                    navigate(Screen.Settings)
                    record(text, Outcome.Local, "Settings", "")
                }
            }
            Command.Home -> {
                navigate(Screen.Home)
                record(text, Outcome.Local, "Home", "")
            }
            Command.Apps -> {
                if (lockedForDriving) {
                    record(text, Outcome.Failed, "Locked while driving", "Say \"open\" and an app name instead.")
                } else {
                    if (inCar) navigate(Screen.Home)
                    setDrawer(true)
                    record(text, Outcome.Local, "All apps", "")
                }
            }
            Command.Maps -> {
                effectChannel.trySend(Effect.OpenMaps)
                record(text, Outcome.Local, "Opening navigation", "")
            }
            Command.Music -> {
                effectChannel.trySend(Effect.OpenMusic)
                record(text, Outcome.Local, "Opening music", "")
            }
            is Command.Cloud -> {
                val url = settings.value?.gatewayUrl.orEmpty()
                val sealed = settings.value?.metalTokenSealed.orEmpty()
                if (url.isBlank() || sealed.isBlank()) {
                    record(text, Outcome.Cloud, CLOUD_NOT_CONNECTED, "Kept in your local command history. Nothing was sent anywhere.")
                } else {
                    askMetal(text, url, sealed)
                }
            }
        }
    }

    private fun openApp(text: String, query: String) {
        when (val s = apps.value) {
            AppsState.Loading -> record(text, Outcome.Failed, "Still reading your apps", "Try again in a second.")
            is AppsState.Failed -> record(text, Outcome.Failed, "Couldn't read installed apps", s.message)
            is AppsState.Ready -> {
                val match = FuzzyMatcher.bestMatch(query, s.apps) { it.label }
                if (match == null) {
                    record(text, Outcome.NoMatch, "No app matches \"$query\"", "Nothing installed sounds like that. Open the app drawer to browse.")
                } else {
                    effectChannel.trySend(Effect.Launch(match.item))
                    record(text, Outcome.Local, "Opening ${match.label}", "")
                }
            }
        }
    }

    /** Hand a command to your own kestrel-runner and show what it says. */
    private fun askMetal(text: String, url: String, sealed: String) {
        showStatus(Outcome.Cloud, "Asking your Kestrel…", text)
        viewModelScope.launch {
            val reply = withContext(Dispatchers.IO) {
                val token = TokenVault.open(sealed)
                if (token == null) MetalClient.Reply("", "error", "", "Your sign-in can't be read on this device any more — sign in again in Settings.")
                else MetalClient.ask(url, token, text)
            }
            val err = reply.error
            when {
                err != null && reply.text.isBlank() -> record(text, Outcome.Failed, "Your Kestrel couldn't do that", err)
                reply.status == "needs_you" -> record(text, Outcome.Cloud, "Needs you on the desktop", reply.text.ifBlank { err.orEmpty() })
                else -> record(text, Outcome.Cloud, if (reply.realm.isBlank()) "Kestrel" else "Kestrel · ${reply.realm}", reply.text)
            }
        }
    }

    private fun record(text: String, outcome: Outcome, title: String, body: String) {
        showStatus(outcome, title, body)
        viewModelScope.launch {
            settingsRepo.addHistory(HistoryEntry(System.currentTimeMillis(), text, outcome, title))
        }
    }

    private companion object {
        const val K_SCREEN = "screen"
        const val K_DRAWER = "drawer"
        const val K_GHOST = "ghost"
        const val K_HISTORY = "history"
        const val K_COMMAND = "command"
        const val K_QUERY = "query"
        const val K_DRIVING = "driving"
    }
}
