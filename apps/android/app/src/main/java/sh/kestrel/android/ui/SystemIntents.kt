package sh.kestrel.android.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.core.net.toUri
import sh.kestrel.android.data.AppEntry

/**
 * Every intent Kestrel fires at other apps lives here. Each call returns null on success or a
 * human-readable reason on failure, so a missing or uninstalled app never crashes the launcher.
 */
object SystemIntents {

    fun launchApp(context: Context, app: AppEntry): String? {
        val intent = Intent(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER)
            .setComponent(app.component)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
        return start(context, intent, "${app.label} isn't installed any more.")
    }

    /** Default navigation app via a plain geo: URI — works with any maps app, no Play Services. */
    fun openMaps(context: Context): String? {
        val intent = Intent(Intent.ACTION_VIEW, "geo:0,0?q=".toUri())
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (!canResolve(context, intent)) return "No navigation app is installed. Install one (e.g. Organic Maps, OsmAnd or Google Maps)."
        return start(context, intent, "No navigation app is installed.")
    }

    /** The user's default music app (CATEGORY_APP_MUSIC selector). */
    fun openMusic(context: Context): String? {
        val intent = Intent.makeMainSelectorActivity(Intent.ACTION_MAIN, Intent.CATEGORY_APP_MUSIC)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return start(context, intent, "No music app is installed.")
    }

    fun openHomeSettings(context: Context): String? {
        val home = Intent(Settings.ACTION_HOME_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (start(context, home, "") == null) return null
        // Some OEM builds lack the Home settings screen; the default-apps screen is next best.
        val defaults = Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (start(context, defaults, "") == null) return null
        return start(context, Intent(Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), "This device has no settings screen for choosing a launcher.")
    }

    fun openAppDetails(context: Context, packageName: String): String? {
        val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return start(context, intent, "Couldn't open app info.")
    }

    fun isDefaultLauncher(context: Context): Boolean {
        val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
        val info = runCatching {
            context.packageManager.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)
        }.getOrNull()
        return info?.activityInfo?.packageName == context.packageName
    }

    private fun canResolve(context: Context, intent: Intent): Boolean = runCatching {
        context.packageManager.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY).isNotEmpty()
    }.getOrDefault(false)

    private fun start(context: Context, intent: Intent, notFound: String): String? = try {
        context.startActivity(intent)
        null
    } catch (_: ActivityNotFoundException) {
        notFound
    } catch (e: SecurityException) {
        "Android blocked that launch: ${e.message ?: "permission denied"}"
    } catch (e: RuntimeException) {
        "Couldn't open it: ${e.message ?: e.javaClass.simpleName}"
    }
}
