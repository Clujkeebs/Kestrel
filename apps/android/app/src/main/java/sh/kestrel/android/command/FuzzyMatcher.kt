package sh.kestrel.android.command

import java.text.Normalizer
import java.util.Locale

/**
 * Offline fuzzy matching of a spoken/typed app name against installed app labels.
 *
 * Pure Kotlin (no Android types) so it is unit-tested on the JVM. Scores are in 0..1:
 *  1.00 exact (after normalisation), 0.95 exact ignoring spaces ("you tube" → "YouTube"),
 *  0.90 label starts with query, 0.85 a word in the label starts with query,
 *  0.80 initials match ("gm" → "Google Maps"), 0.70 substring,
 *  otherwise an edit-distance similarity against the label, each word and the squashed label.
 *  Anything under [threshold] is not a match: we would rather say "no app matches" than open
 *  the wrong app.
 */
object FuzzyMatcher {

    const val DEFAULT_THRESHOLD = 0.62

    data class Match<T>(val item: T, val label: String, val score: Double)

    fun <T> bestMatch(
        query: String,
        items: List<T>,
        threshold: Double = DEFAULT_THRESHOLD,
        label: (T) -> String,
    ): Match<T>? = rank(query, items, threshold, label).firstOrNull()

    /** All items scoring at least [threshold], best first; ties prefer the shorter label. */
    fun <T> rank(
        query: String,
        items: List<T>,
        threshold: Double = DEFAULT_THRESHOLD,
        label: (T) -> String,
    ): List<Match<T>> {
        val q = normalize(query)
        if (q.isEmpty()) return emptyList()
        return items.asSequence()
            .map { val l = label(it); Match(it, l, score(q, normalize(l))) }
            .filter { it.score >= threshold }
            .sortedWith(compareByDescending<Match<T>> { it.score }.thenBy { it.label.length }.thenBy { it.label })
            .toList()
    }

    /** Score an already-normalised query against an already-normalised label. */
    fun score(q: String, l: String): Double {
        if (q.isEmpty() || l.isEmpty()) return 0.0
        if (q == l) return 1.0
        val qSquashed = q.replace(" ", "")
        val lSquashed = l.replace(" ", "")
        if (qSquashed == lSquashed) return 0.95
        if (l.startsWith(q)) return 0.90
        val words = l.split(' ').filter { it.isNotEmpty() }
        if (q.length >= 2 && words.any { it.startsWith(q) }) return 0.85
        if (qSquashed.length >= 2 && words.size >= 2 && words.joinToString("") { it.take(1) } == qSquashed) return 0.80
        if (q.length >= 3 && (l.contains(q) || lSquashed.contains(qSquashed))) return 0.70

        val candidates = buildList {
            add(l)
            add(lSquashed)
            addAll(words)
            // Prefix of the label the same length as the query: "spotfy" vs "spotify music".
            if (lSquashed.length > qSquashed.length) add(lSquashed.take(qSquashed.length + 1))
        }
        val best = candidates.maxOf { similarity(qSquashed, it.replace(" ", "")) }
        // Edit similarity is capped below the structural matches above.
        return best * 0.9
    }

    /** 1 - normalised Levenshtein distance. */
    fun similarity(a: String, b: String): Double {
        if (a.isEmpty() && b.isEmpty()) return 1.0
        val maxLen = maxOf(a.length, b.length)
        return 1.0 - levenshtein(a, b).toDouble() / maxLen
    }

    fun levenshtein(a: String, b: String): Int {
        if (a == b) return 0
        if (a.isEmpty()) return b.length
        if (b.isEmpty()) return a.length
        var prev = IntArray(b.length + 1) { it }
        var cur = IntArray(b.length + 1)
        for (i in 1..a.length) {
            cur[0] = i
            for (j in 1..b.length) {
                val cost = if (a[i - 1] == b[j - 1]) 0 else 1
                cur[j] = minOf(cur[j - 1] + 1, prev[j] + 1, prev[j - 1] + cost)
            }
            val t = prev; prev = cur; cur = t
        }
        return prev[b.length]
    }

    private val diacritics = Regex("\\p{Mn}+")
    private val nonAlnum = Regex("[^\\p{L}\\p{N}]+")

    /** Lowercase, strip accents and punctuation, collapse whitespace. */
    fun normalize(s: String): String {
        val decomposed = Normalizer.normalize(s, Normalizer.Form.NFD)
        return diacritics.replace(decomposed, "")
            .lowercase(Locale.ROOT)
            .replace(nonAlnum, " ")
            .trim()
            .replace(Regex(" +"), " ")
    }
}
