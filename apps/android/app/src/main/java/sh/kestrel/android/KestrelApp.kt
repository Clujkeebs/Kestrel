package sh.kestrel.android

import android.app.Application
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import sh.kestrel.android.data.AppRepository
import sh.kestrel.android.data.SettingsRepository

/** Process-wide singletons. No DI framework: two repositories don't need one. */
class KestrelApp : Application() {
    val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val settings: SettingsRepository by lazy { SettingsRepository(this) }
    val apps: AppRepository by lazy { AppRepository(this, appScope) }
}
