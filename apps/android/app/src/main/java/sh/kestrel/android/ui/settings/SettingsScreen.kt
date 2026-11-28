package sh.kestrel.android.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import sh.kestrel.android.BuildConfig
import sh.kestrel.android.R
import sh.kestrel.android.data.LauncherSettings
import sh.kestrel.android.ui.components.KButton
import sh.kestrel.android.ui.components.KIconButton
import sh.kestrel.android.ui.components.KTextField
import sh.kestrel.android.ui.components.KToggle
import sh.kestrel.android.ui.components.SectionLabel
import sh.kestrel.android.ui.components.kCard
import sh.kestrel.android.ui.theme.Accent
import sh.kestrel.android.metal.MetalClient
import sh.kestrel.android.ui.theme.KType
import sh.kestrel.android.ui.theme.LocalPalette

/** Validation for the stored gateway URL. Pure so it is unit-testable. */
object GatewayUrl {
    /** null = valid (or empty, which clears it); otherwise the reason it's rejected. */
    fun problem(raw: String): String? {
        val u = raw.trim()
        if (u.isEmpty()) return null
        if (u.any { it.isWhitespace() }) return "No spaces allowed."
        val scheme = u.substringBefore("://", missingDelimiterValue = "")
        if (scheme != "https" && scheme != "http") return "Start with https:// (or http:// for a LAN VM)."
        val host = u.substringAfter("://").substringBefore('/').substringBefore('?').substringBefore('#')
        if (host.isEmpty() || host.startsWith(":") || host.startsWith(".")) return "Missing host name."
        return null
    }
}

data class VoiceStatus(val micGranted: Boolean, val recognizerAvailable: Boolean)

@Composable
fun SettingsScreen(
    settings: LauncherSettings,
    isDefaultLauncher: Boolean,
    voice: VoiceStatus,
    onAccent: (Accent) -> Unit,
    onGatewayUrl: (String) -> Unit,
    onMetalSignIn: (String, String, Boolean) -> Unit,
    onMetalSignOut: () -> Unit,
    onStartInCar: (Boolean) -> Unit,
    onCarNight: (Boolean) -> Unit,
    onSetDefaultLauncher: () -> Unit,
    onRequestMic: () -> Unit,
    onOpenAppSettings: () -> Unit,
    onClearHistory: () -> Unit,
    onBack: () -> Unit,
) {
    val p = LocalPalette.current
    var url by rememberSaveable { mutableStateOf(settings.gatewayUrl) }
    // Never saved across process death; the password is sent once and only the session is kept.
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var urlTouched by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(settings.gatewayUrl) { if (!urlTouched) url = settings.gatewayUrl }
    val urlProblem = if (url.isBlank()) null else MetalClient.urlProblem(url)

    Column(
        Modifier
            .fillMaxSize()
            .background(p.wall)
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding(),
    ) {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            KIconButton(R.drawable.ic_k_close, "Close settings", onBack)
            BasicText("Settings", style = KType.title.copy(color = p.ink))
        }
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .widthIn(max = 640.dp),
        ) {
            Section("Accent") {
                BasicText("One accent drives the whole launcher.", style = KType.small.copy(color = p.mute))
                Spacer(Modifier.height(12.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Accent.entries.forEach { a ->
                        val selected = a == settings.accent
                        Row(
                            Modifier
                                .heightIn(min = 48.dp)
                                .clip(CircleShape)
                                .background(if (selected) p.raised else Color.Transparent)
                                .border(1.dp, if (selected) a.color else p.line, CircleShape)
                                .clickable(role = Role.RadioButton) { onAccent(a) }
                                .semantics { this.selected = selected }
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(Modifier.size(16.dp).clip(CircleShape).background(a.color))
                            Spacer(Modifier.width(8.dp))
                            BasicText(a.label, style = KType.small.copy(color = if (selected) p.ink else p.mute))
                        }
                    }
                }
            }

            Section("Launcher") {
                BasicText(
                    if (isDefaultLauncher) "Kestrel is your default home app." else "Kestrel isn't your default home app yet.",
                    style = KType.body.copy(color = p.ink),
                )
                Spacer(Modifier.height(10.dp))
                KButton("Set as default launcher", onSetDefaultLauncher, primary = !isDefaultLauncher)
            }

            Section("Car Mode") {
                KToggle(
                    settings.startInCarMode, onStartInCar, "Start in Car Mode",
                    sub = "Boot and Home go straight to Car Mode. Use this on a CarPlay / Android Auto AI box.",
                )
                KToggle(settings.carNightMode, onCarNight, "Night-red display", sub = "Dim red on black for driving at night.")
            }

            Section("Voice") {
                val line = when {
                    !voice.recognizerAvailable -> "No speech recognizer is installed or enabled on this device. Commands can still be typed."
                    !voice.micGranted -> "Microphone permission is off, so the orb can't listen."
                    else -> "Ready. Speech is recognised on-device when your device supports it."
                }
                BasicText(line, style = KType.body.copy(color = p.ink))
                if (voice.recognizerAvailable && !voice.micGranted) {
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        KButton("Allow microphone", onRequestMic, primary = true)
                        KButton("App settings", onOpenAppSettings)
                    }
                }
                Spacer(Modifier.height(10.dp))
                KButton("Clear command history", onClearHistory)
            }

            Section("Kestrel Metal") {
                BasicText(
                    "Send anything that is not a local command to your Kestrel server (kestrel-runner --serve, for example on Railway). Sign in with your Kestrel account; your own model key lives there. Risky actions are never approved from the phone: they come back as needs-you.",
                    style = KType.small.copy(color = p.mute),
                )
                Spacer(Modifier.height(12.dp))
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 50.dp)
                        .kCard(radius = 14.dp)
                        .padding(horizontal = 14.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    KTextField(
                        value = url,
                        onValueChange = { url = it; urlTouched = true },
                        placeholder = "https://homeserver.tailnet.ts.net",
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done, autoCorrectEnabled = false),
                        onSubmit = { if (GatewayUrl.problem(url) == null) { onGatewayUrl(url); urlTouched = false } },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Spacer(Modifier.height(8.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    BasicText(
                        when {
                            urlProblem != null -> urlProblem
                            url.trim() == settings.gatewayUrl -> if (url.isBlank()) "No gateway saved." else "Saved."
                            else -> "Not saved yet."
                        },
                        style = KType.small.copy(color = if (urlProblem != null) p.danger else p.faint),
                        modifier = Modifier.weight(1f),
                    )
                    KButton(
                        "Save",
                        { onGatewayUrl(url); urlTouched = false },
                        enabled = urlProblem == null && url.trim() != settings.gatewayUrl,
                    )
                }
                if (settings.metalTokenSealed.isNotBlank()) {
                    Spacer(Modifier.height(12.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        BasicText("Signed in. Your session is encrypted with this device's keystore.", style = KType.small.copy(color = p.faint), modifier = Modifier.weight(1f))
                        KButton("Sign out", onMetalSignOut)
                    }
                } else {
                    Spacer(Modifier.height(12.dp))
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 50.dp)
                            .kCard(radius = 14.dp)
                            .padding(horizontal = 14.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        KTextField(
                            value = username,
                            onValueChange = { username = it },
                            placeholder = "Email or username",
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Text, imeAction = ImeAction.Next, autoCorrectEnabled = false),
                            onSubmit = {  },
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    Spacer(Modifier.height(12.dp))
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 50.dp)
                            .kCard(radius = 14.dp)
                            .padding(horizontal = 14.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        KTextField(
                            value = password,
                            onValueChange = { password = it },
                            placeholder = "Password",
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done, autoCorrectEnabled = false),
                            onSubmit = { if (MetalClient.credentialsProblem(username, password) == null) { onMetalSignIn(username, password, false); password = "" } },
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val cp = if (username.isBlank() && password.isBlank()) null else MetalClient.credentialsProblem(username, password)
                        BasicText(
                            cp ?: "Use your Kestrel username and password. New? Create an account, then add your own model key on your Kestrel (Kilo has free models).",
                            style = KType.small.copy(color = if (cp != null) p.danger else p.faint),
                            modifier = Modifier.weight(1f),
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    Row {
                        val ok = MetalClient.credentialsProblem(username, password) == null && settings.gatewayUrl.isNotBlank()
                        KButton("Sign in", { onMetalSignIn(username, password, false); password = "" }, enabled = ok)
                        Spacer(Modifier.width(8.dp))
                        KButton("Create account", { onMetalSignIn(username, password, true); password = "" }, enabled = ok)
                    }
                }
            }

            Section("About") {
                BasicText("Kestrel for Android ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})", style = KType.body.copy(color = p.ink))
                BasicText("Tier 1 launcher · ${BuildConfig.APPLICATION_ID}", style = KType.small.copy(color = p.mute))
                Spacer(Modifier.height(6.dp))
                BasicText(
                    "No analytics, no trackers, no Google Play Services. The only network traffic is to the Kestrel Metal you connect, and only when you send it a command.",
                    style = KType.small.copy(color = p.mute),
                )
                Spacer(Modifier.height(6.dp))
                BasicText("Open source · Apache-2.0", style = KType.small.copy(color = p.faint))
            }
            Spacer(Modifier.height(32.dp))
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Spacer(Modifier.height(20.dp))
    SectionLabel(title)
    Spacer(Modifier.height(10.dp))
    Column(
        Modifier
            .fillMaxWidth()
            .kCard(radius = 18.dp)
            .padding(16.dp),
        content = content,
    )
}
