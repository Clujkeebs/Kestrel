package sh.kestrel.android.command

/**
 * What a typed or spoken utterance asks the launcher to do.
 *
 * Only these commands run locally and offline. Everything else is [Cloud]: it is recorded in
 * the local history and the UI says honestly that the Kestrel Cloud gateway is not connected.
 */
sealed interface Command {
    data object Empty : Command
    data class OpenApp(val query: String) : Command
    data object CarMode : Command
    data object ExitCarMode : Command
    data object Settings : Command
    data object Home : Command
    data object Apps : Command
    data object Maps : Command
    data object Music : Command
    data class Cloud(val text: String) : Command
}

object CommandParser {

    private val wakeWords = listOf("hey kestrel", "ok kestrel", "okay kestrel", "kestrel")
    private val politeness = listOf("please", "can you", "could you", "would you")
    private val openVerbs = listOf("open", "launch", "start", "run", "show me", "go to", "switch to")

    private val carModePhrases = setOf("car mode", "car", "drive mode", "driving mode", "carplay", "car play")
    private val exitCarPhrases = setOf(
        "exit car mode", "leave car mode", "close car mode", "stop car mode", "quit car mode",
        "car mode off", "turn off car mode", "exit", "exit car",
    )
    private val settingsPhrases = setOf("settings", "kestrel settings", "launcher settings", "preferences")
    private val homePhrases = setOf("home", "go home", "home screen")
    private val appsPhrases = setOf("apps", "all apps", "app drawer", "drawer")
    private val mapsPhrases = setOf("maps", "map", "navigation", "navigate")
    private val musicPhrases = setOf("music", "media", "play music")

    fun parse(raw: String): Command {
        var t = FuzzyMatcher.normalize(raw)
        if (t.isEmpty()) return Command.Empty
        t = stripLeading(t, wakeWords)
        t = stripLeading(t, politeness)
        t = t.removeSuffix(" please").trim()
        if (t.isEmpty()) return Command.Empty

        // Fixed phrases first, with or without an "open"/"start" verb in front.
        if (t in exitCarPhrases) return Command.ExitCarMode
        if (t.startsWith("turn on ") && t.removePrefix("turn on ") in carModePhrases) return Command.CarMode
        if (t.endsWith(" on") && t.removeSuffix(" on") in carModePhrases) return Command.CarMode
        fixedPhrase(t)?.let { return it }

        val verb = openVerbs.firstOrNull { t == it || t.startsWith("$it ") }
        if (verb != null) {
            val target = stripLeading(t.removePrefix(verb).trim(), listOf("the", "my"))
                .removeSuffix(" app").trim()
            if (target.isEmpty()) return Command.Cloud(raw.trim())
            fixedPhrase(target)?.let { return it }
            return Command.OpenApp(target)
        }
        return Command.Cloud(raw.trim())
    }

    private fun fixedPhrase(t: String): Command? = when (t) {
        in carModePhrases -> Command.CarMode
        in settingsPhrases -> Command.Settings
        in homePhrases -> Command.Home
        in appsPhrases -> Command.Apps
        in mapsPhrases -> Command.Maps
        in musicPhrases -> Command.Music
        else -> null
    }

    private fun stripLeading(t: String, prefixes: List<String>): String {
        var s = t
        var changed = true
        while (changed) {
            changed = false
            for (p in prefixes) {
                if (s == p) return ""
                if (s.startsWith("$p ")) {
                    s = s.removePrefix("$p ").trim()
                    changed = true
                }
            }
        }
        return s
    }
}
