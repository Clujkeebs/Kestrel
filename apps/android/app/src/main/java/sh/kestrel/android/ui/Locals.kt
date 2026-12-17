package sh.kestrel.android.ui

import androidx.compose.runtime.staticCompositionLocalOf
import sh.kestrel.android.data.AppRepository

/** Lets leaf composables (app icons) load icons without threading the repository through every screen. */
val LocalAppRepository = staticCompositionLocalOf<AppRepository?> { null }
