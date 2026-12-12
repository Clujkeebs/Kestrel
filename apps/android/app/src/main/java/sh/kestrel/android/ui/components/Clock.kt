package sh.kestrel.android.ui.components

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale

data class ClockText(val time: String, val date: String, val amPm: String?)

/**
 * The current time, refreshed by the system minute tick (and on resume, timezone or clock
 * change). TIME_TICK is driven by the real wall clock, so the display is never stale after the
 * device wakes from deep sleep — unlike a coroutine delay loop.
 */
@Composable
fun rememberClock(): ClockText {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var now by remember { mutableStateOf(ZonedDateTime.now()) }

    DisposableEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context?, i: Intent?) {
                now = ZonedDateTime.now()
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_TIME_TICK)
            addAction(Intent.ACTION_TIME_CHANGED)
            addAction(Intent.ACTION_TIMEZONE_CHANGED)
            addAction(Intent.ACTION_DATE_CHANGED)
        }
        // System-only (protected) broadcasts; see AppRepository for why this is EXPORTED.
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_EXPORTED)
        onDispose { runCatching { context.unregisterReceiver(receiver) } }
    }
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, e -> if (e == Lifecycle.Event.ON_RESUME) now = ZonedDateTime.now() }
        lifecycle.addObserver(obs)
        onDispose { lifecycle.removeObserver(obs) }
    }

    val is24 = DateFormat.is24HourFormat(context)
    // Read through LocalConfiguration so a locale change recomposes.
    val locale = LocalConfiguration.current.locales[0] ?: Locale.ROOT
    return remember(now, is24, locale) {
        val time = now.format(DateTimeFormatter.ofPattern(if (is24) "HH:mm" else "h:mm", locale))
        val amPm = if (is24) null else now.format(DateTimeFormatter.ofPattern("a", locale))
        val date = now.format(DateTimeFormatter.ofPattern("EEEE, d MMMM", locale))
        ClockText(time, date, amPm)
    }
}
