package sh.kestrel.android.command

import org.junit.Assert.assertEquals
import org.junit.Test

class CommandParserTest {

    private fun p(s: String) = CommandParser.parse(s)

    @Test fun openApp() {
        assertEquals(Command.OpenApp("spotify"), p("open Spotify"))
        assertEquals(Command.OpenApp("google maps"), p("Launch Google Maps"))
        assertEquals(Command.OpenApp("camera"), p("start the camera app"))
        assertEquals(Command.OpenApp("whatsapp"), p("Hey Kestrel, open WhatsApp please"))
        assertEquals(Command.OpenApp("youtube"), p("could you open my YouTube"))
    }

    @Test fun carMode() {
        assertEquals(Command.CarMode, p("car mode"))
        assertEquals(Command.CarMode, p("Car Mode."))
        assertEquals(Command.CarMode, p("open car mode"))
        assertEquals(Command.CarMode, p("start car mode"))
        assertEquals(Command.CarMode, p("turn on car mode"))
        assertEquals(Command.CarMode, p("kestrel driving mode"))
    }

    @Test fun exitCarMode() {
        assertEquals(Command.ExitCarMode, p("exit car mode"))
        assertEquals(Command.ExitCarMode, p("Leave car mode"))
    }

    @Test fun settings() {
        assertEquals(Command.Settings, p("settings"))
        assertEquals(Command.Settings, p("Open settings"))
        assertEquals(Command.Settings, p("kestrel settings"))
    }

    @Test fun builtIns() {
        assertEquals(Command.Maps, p("navigation"))
        assertEquals(Command.Maps, p("open maps"))
        assertEquals(Command.Music, p("play music"))
        assertEquals(Command.Apps, p("all apps"))
        assertEquals(Command.Home, p("go home"))
    }

    @Test fun everythingElseGoesToCloud() {
        assertEquals(Command.Cloud("What's the weather tomorrow?"), p("What's the weather tomorrow?"))
        assertEquals(Command.Cloud("summarise my email"), p("summarise my email"))
        // A bare verb with nothing to open is not a local command.
        assertEquals(Command.Cloud("open"), p("open"))
    }

    @Test fun emptyInput() {
        assertEquals(Command.Empty, p(""))
        assertEquals(Command.Empty, p("   "))
        assertEquals(Command.Empty, p("?!"))
        assertEquals(Command.Empty, p("hey kestrel"))
    }
}
