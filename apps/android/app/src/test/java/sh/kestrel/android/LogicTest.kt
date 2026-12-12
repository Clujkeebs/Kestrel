package sh.kestrel.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import sh.kestrel.android.data.AppEntry
import sh.kestrel.android.data.HistoryEntry
import sh.kestrel.android.data.Outcome
import sh.kestrel.android.ui.drawer.DrawerRow
import sh.kestrel.android.ui.drawer.drawerRows
import sh.kestrel.android.ui.settings.GatewayUrl
import sh.kestrel.android.ui.theme.Accent

class LogicTest {

    @Test fun historyRoundTrips() {
        val e = HistoryEntry(1_700_000_000_000, "what's\u001Fnext", Outcome.Cloud, "detail")
        val back = HistoryEntry.decode(e.encode())
        assertNotNull(back)
        assertEquals(Outcome.Cloud, back!!.outcome)
        assertEquals("what's next", back.text) // separator characters are scrubbed
        assertNull(HistoryEntry.decode("garbage"))
        assertNull(HistoryEntry.decode("x\u001FLocal\u001Fa\u001Fb"))
    }

    @Test fun gatewayUrlValidation() {
        assertNull(GatewayUrl.problem(""))
        assertNull(GatewayUrl.problem("https://vm.kestrel.example"))
        assertNull(GatewayUrl.problem("http://192.168.1.20:8080/api"))
        assertNotNull(GatewayUrl.problem("vm.kestrel.example"))
        assertNotNull(GatewayUrl.problem("ftp://x"))
        assertNotNull(GatewayUrl.problem("https://"))
        assertNotNull(GatewayUrl.problem("https://a b"))
    }

    @Test fun accentFallsBackToSignalOrange() {
        assertEquals(Accent.SignalOrange, Accent.fromId(null))
        assertEquals(Accent.SignalOrange, Accent.fromId("nope"))
        assertEquals(Accent.Glacier, Accent.fromId("glacier"))
    }

    @Test fun drawerGroupsByLetterWithUniqueKeys() {
        val apps = listOf("Alpha", "Avocado", "1Password", "Beta", "Ångström", "漢字").map { AppEntry(it, "p.$it", "A") }
        val rows = drawerRows(apps, "")
        assertEquals(rows.size, rows.map { it.key }.toSet().size)
        val headers = rows.filterIsInstance<DrawerRow.Header>().map { it.letter }
        assertEquals(listOf("A", "#", "B", "A", "漢"), headers)
        val searched = drawerRows(apps, "beta")
        assertEquals("Beta", (searched.first() as DrawerRow.App).app.label)
    }
}
