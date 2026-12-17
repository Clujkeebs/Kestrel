package sh.kestrel.android.data

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.text.Collator
import java.util.Locale

/** One launchable activity. [key] ("package/activity") is what the dock persists. */
data class AppEntry(
    val label: String,
    val packageName: String,
    val activityName: String,
) {
    val key: String get() = "$packageName/$activityName"
    val component: ComponentName get() = ComponentName(packageName, activityName)
}

sealed interface AppsState {
    data object Loading : AppsState
    data class Ready(val apps: List<AppEntry>) : AppsState
    data class Failed(val message: String) : AppsState
}

/**
 * Installed apps, read from PackageManager with the standard launcher intent query
 * (MAIN + LAUNCHER). Re-queried whenever a package is added, removed, changed or a
 * profile/storage becomes available, so the drawer never shows stale or missing apps.
 */
class AppRepository(context: Context, private val scope: CoroutineScope) {

    private val appContext = context.applicationContext
    private val pm: PackageManager = appContext.packageManager
    private val _state = MutableStateFlow<AppsState>(AppsState.Loading)
    val state: StateFlow<AppsState> = _state.asStateFlow()
    private val refreshLock = Mutex()

    // Icons are decoded lazily and kept in a small memory-bounded cache (~1/16 of heap).
    private val iconCache = object : LruCache<String, ImageBitmap>(
        (Runtime.getRuntime().maxMemory() / 16 / 1024).toInt().coerceAtLeast(4 * 1024),
    ) {
        override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 4 / 1024
    }

    private val packageReceiver = object : BroadcastReceiver() {
        override fun onReceive(c: Context?, intent: Intent?) {
            intent?.data?.schemeSpecificPart?.let { pkg -> invalidateIcons(pkg) }
            refresh()
        }
    }

    init {
        val pkgFilter = IntentFilter().apply {
            addAction(Intent.ACTION_PACKAGE_ADDED)
            addAction(Intent.ACTION_PACKAGE_REMOVED)
            addAction(Intent.ACTION_PACKAGE_CHANGED)
            addAction(Intent.ACTION_PACKAGE_REPLACED)
            addDataScheme("package")
        }
        val miscFilter = IntentFilter().apply {
            addAction(Intent.ACTION_EXTERNAL_APPLICATIONS_AVAILABLE)
            addAction(Intent.ACTION_EXTERNAL_APPLICATIONS_UNAVAILABLE)
            addAction(Intent.ACTION_LOCALE_CHANGED)
            addAction(Intent.ACTION_MANAGED_PROFILE_AVAILABLE)
            addAction(Intent.ACTION_MANAGED_PROFILE_UNAVAILABLE)
        }
        // Every action here is a protected broadcast only the system can send, so EXPORTED is
        // safe — and NOT_EXPORTED would route pre-33 devices through a custom signature
        // permission for no benefit.
        ContextCompat.registerReceiver(appContext, packageReceiver, pkgFilter, ContextCompat.RECEIVER_EXPORTED)
        ContextCompat.registerReceiver(appContext, packageReceiver, miscFilter, ContextCompat.RECEIVER_EXPORTED)
        refresh()
    }

    fun refresh() {
        scope.launch {
            refreshLock.withLock {
                val result = runCatching { withContext(Dispatchers.IO) { queryLauncherApps() } }
                _state.value = result.fold(
                    onSuccess = { AppsState.Ready(it) },
                    onFailure = { e ->
                        // Keep the last good list if we had one; a transient failure must not
                        // empty the user's launcher.
                        (_state.value as? AppsState.Ready) ?: AppsState.Failed(e.message ?: "Could not read installed apps")
                    },
                )
            }
        }
    }

    private fun queryLauncherApps(): List<AppEntry> {
        val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        val resolved = if (android.os.Build.VERSION.SDK_INT >= 33) {
            pm.queryIntentActivities(intent, PackageManager.ResolveInfoFlags.of(0L))
        } else {
            @Suppress("DEPRECATION")
            pm.queryIntentActivities(intent, 0)
        }
        val self = appContext.packageName
        val collator = Collator.getInstance(Locale.getDefault()).apply { strength = Collator.PRIMARY }
        return resolved.asSequence()
            .mapNotNull { ri ->
                val ai = ri.activityInfo ?: return@mapNotNull null
                if (ai.packageName == self) return@mapNotNull null
                val label = runCatching { ri.loadLabel(pm).toString() }.getOrNull()
                    ?.trim()?.takeIf { it.isNotEmpty() } ?: ai.packageName
                AppEntry(label = label, packageName = ai.packageName, activityName = ai.name)
            }
            .distinctBy { it.key }
            .sortedWith { a, b -> collator.compare(a.label, b.label) }
            .toList()
    }

    /** Decodes an app icon off the main thread. Returns null if the app vanished. */
    suspend fun loadIcon(app: AppEntry, sizePx: Int): ImageBitmap? {
        val cacheKey = "${app.key}@$sizePx"
        iconCache.get(cacheKey)?.let { return it }
        return withContext(Dispatchers.IO) {
            runCatching {
                val drawable = pm.getActivityIcon(app.component)
                drawable.toBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888).asImageBitmap()
            }.getOrNull()?.also { iconCache.put(cacheKey, it) }
        }
    }

    private fun invalidateIcons(pkg: String) {
        iconCache.snapshot().keys.filter { it.startsWith("$pkg/") }.forEach { iconCache.remove(it) }
    }
}
