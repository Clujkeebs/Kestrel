package sh.kestrel.android.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.map
import sh.kestrel.android.ui.theme.Accent
import java.io.IOException

/** Everything the launcher persists. Stored only on this device; never sent anywhere. */
data class LauncherSettings(
    val accent: Accent = Accent.SignalOrange,
    /** Your kestrel-runner phone bridge, e.g. https://homeserver.tail1234.ts.net */
    val gatewayUrl: String = "",
    /** The bridge token, AES-GCM sealed by an Android Keystore key (see TokenVault). */
    val metalTokenSealed: String = "",
    val startInCarMode: Boolean = false,
    val carNightMode: Boolean = false,
    val dock: List<String> = emptyList(),
    val history: List<HistoryEntry> = emptyList(),
)

enum class Outcome { Local, NoMatch, Cloud, Failed }

/** One command the user gave, with what actually happened. */
data class HistoryEntry(val atMillis: Long, val text: String, val outcome: Outcome, val detail: String) {
    fun encode(): String = listOf(atMillis.toString(), outcome.name, clean(text), clean(detail)).joinToString(FIELD)

    companion object {
        private const val FIELD = "\u001F"
        const val RECORD = "\u001E"
        private fun clean(s: String) = s.replace(FIELD, " ").replace(RECORD, " ")

        fun decode(s: String): HistoryEntry? {
            val p = s.split(FIELD)
            if (p.size != 4) return null
            val at = p[0].toLongOrNull() ?: return null
            val outcome = runCatching { Outcome.valueOf(p[1]) }.getOrNull() ?: return null
            return HistoryEntry(at, p[2], outcome, p[3])
        }
    }
}

private val Context.kestrelDataStore: DataStore<Preferences> by preferencesDataStore(
    name = "kestrel_settings",
    // A corrupt file must never brick the home screen: start fresh instead of crashing.
    corruptionHandler = ReplaceFileCorruptionHandler { emptyPreferences() },
)

class SettingsRepository(context: Context) {

    private val store = context.applicationContext.kestrelDataStore

    private object Keys {
        val accent = stringPreferencesKey("accent")
        val gatewayUrl = stringPreferencesKey("gateway_url")
        val metalToken = stringPreferencesKey("metal_token_sealed")
        val startInCar = booleanPreferencesKey("start_in_car_mode")
        val carNight = booleanPreferencesKey("car_night_mode")
        val dock = stringPreferencesKey("dock")
        val history = stringPreferencesKey("history")
    }

    val settings: Flow<LauncherSettings> = store.data
        .catch { e -> if (e is IOException) emit(emptyPreferences()) else throw e }
        .map { p ->
            LauncherSettings(
                accent = Accent.fromId(p[Keys.accent]),
                gatewayUrl = p[Keys.gatewayUrl].orEmpty(),
                metalTokenSealed = p[Keys.metalToken].orEmpty(),
                startInCarMode = p[Keys.startInCar] ?: false,
                carNightMode = p[Keys.carNight] ?: false,
                dock = p[Keys.dock].orEmpty().split('\n').filter { it.isNotBlank() },
                history = p[Keys.history].orEmpty().split(HistoryEntry.RECORD)
                    .mapNotNull { if (it.isBlank()) null else HistoryEntry.decode(it) },
            )
        }

    suspend fun setAccent(accent: Accent) = safeEdit { it[Keys.accent] = accent.id }
    suspend fun setGatewayUrl(url: String) = safeEdit { it[Keys.gatewayUrl] = url.trim() }
    suspend fun setMetalTokenSealed(sealed: String) = safeEdit { it[Keys.metalToken] = sealed }
    suspend fun setStartInCarMode(on: Boolean) = safeEdit { it[Keys.startInCar] = on }
    suspend fun setCarNightMode(on: Boolean) = safeEdit { it[Keys.carNight] = on }

    /** Pins or unpins; returns false if the dock was full. */
    suspend fun toggleDock(key: String, maxSize: Int): Boolean {
        var ok = true
        safeEdit { p ->
            val cur = p[Keys.dock].orEmpty().split('\n').filter { it.isNotBlank() }.toMutableList()
            if (key in cur) cur.remove(key) else if (cur.size >= maxSize) ok = false else cur.add(key)
            p[Keys.dock] = cur.joinToString("\n")
        }
        return ok
    }

    suspend fun addHistory(entry: HistoryEntry, keep: Int = 50) = safeEdit { p ->
        val cur = p[Keys.history].orEmpty().split(HistoryEntry.RECORD).filter { it.isNotBlank() }
        p[Keys.history] = (listOf(entry.encode()) + cur).take(keep).joinToString(HistoryEntry.RECORD)
    }

    suspend fun clearHistory() = safeEdit { it.remove(Keys.history) }

    private suspend fun safeEdit(block: (androidx.datastore.preferences.core.MutablePreferences) -> Unit) {
        // A failed write (full disk, I/O error) is reported by the caller's state not changing;
        // it must not take the launcher down.
        try {
            store.edit { block(it) }
        } catch (_: IOException) {
        }
    }
}
