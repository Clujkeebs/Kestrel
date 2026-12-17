package sh.kestrel.android.command

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FuzzyMatcherTest {

    private val apps = listOf(
        "Camera", "Calendar", "Calculator", "Chrome", "Clock", "Contacts", "Files", "Gmail",
        "Google Maps", "Maps", "Messages", "Phone", "Photos", "Play Store", "Settings",
        "Spotify", "YouTube", "YouTube Music", "WhatsApp", "Organic Maps", "Café Racer",
    )

    private fun best(q: String) = FuzzyMatcher.bestMatch(q, apps) { it }?.item

    @Test fun exactMatchWins() {
        assertEquals("Camera", best("camera"))
        assertEquals("Maps", best("maps"))
    }

    @Test fun caseAndPunctuationAreIgnored() {
        assertEquals("WhatsApp", best("WHATSAPP!"))
        assertEquals("YouTube", best("you-tube"))
    }

    @Test fun spokenSpacingMatchesSquashedLabel() {
        assertEquals("YouTube", best("you tube"))
        assertEquals("WhatsApp", best("whats app"))
    }

    @Test fun prefixMatches() {
        assertEquals("Spotify", best("spot"))
        assertEquals("Calculator", best("calcu"))
    }

    @Test fun shorterLabelWinsTies() {
        // Both start with "youtube"; the plain app is the better guess.
        assertEquals("YouTube", best("youtube"))
    }

    @Test fun wordPrefixMatches() {
        assertEquals("Play Store", best("store"))
    }

    @Test fun initialsMatch() {
        assertEquals("YouTube Music", best("ym"))
        // A real prefix still beats initials: "gm" is Gmail, not Google Maps.
        assertEquals("Gmail", best("gm"))
    }

    @Test fun typosStillMatch() {
        assertEquals("Spotify", best("spotfy"))
        assertEquals("Calendar", best("calender"))
        assertEquals("Chrome", best("chrom"))
    }

    @Test fun accentsAreStripped() {
        assertEquals("Café Racer", best("cafe racer"))
    }

    @Test fun garbageDoesNotMatch() {
        assertNull(best("xylophone"))
        assertNull(best("zzzz"))
        assertNull(best(""))
        assertNull(best("   "))
    }

    @Test fun emptyListReturnsNull() {
        assertNull(FuzzyMatcher.bestMatch("camera", emptyList<String>()) { it })
    }

    @Test fun rankIsSortedBestFirst() {
        val ranked = FuzzyMatcher.rank("maps", apps) { it }
        assertEquals("Maps", ranked.first().item)
        assertTrue(ranked.zipWithNext().all { (a, b) -> a.score >= b.score })
        assertTrue(ranked.any { it.item == "Google Maps" })
    }

    @Test fun levenshteinBasics() {
        assertEquals(0, FuzzyMatcher.levenshtein("abc", "abc"))
        assertEquals(3, FuzzyMatcher.levenshtein("", "abc"))
        assertEquals(1, FuzzyMatcher.levenshtein("kitten", "sitten"))
        assertEquals(3, FuzzyMatcher.levenshtein("kitten", "sitting"))
    }

    @Test fun normalizeCollapsesWhitespace() {
        assertEquals("open google maps", FuzzyMatcher.normalize("  Open,   Google-Maps!! "))
    }
}
