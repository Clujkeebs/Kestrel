package sh.kestrel.android

import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import sh.kestrel.android.ui.CLOUD_NOT_CONNECTED

/**
 * Renders the real launcher on the JVM (Robolectric) at minSdk and targetSdk and walks every
 * screen. Robolectric's device has no launchable apps, no speech recognizer and no maps app,
 * so this also exercises the empty / unavailable paths that must never crash.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36])
class LauncherSmokeTest {

    @get:Rule
    val rule = createAndroidComposeRule<MainActivity>()

    private fun waitForText(text: String) {
        rule.waitUntil(5_000) { rule.onAllNodesWithText(text, substring = true).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun walksEveryScreenWithoutCrashing() {
        // Home
        waitForText("Swipe up for apps")

        // Unknown command → honest cloud card, nothing faked.
        rule.onAllNodes(hasSetTextAction()).onFirst().performTextInput("what's the weather tomorrow")
        rule.onAllNodes(hasSetTextAction()).onFirst().performImeAction()
        waitForText(CLOUD_NOT_CONNECTED)

        // Local command that can't match anything on an empty device.
        rule.onAllNodes(hasSetTextAction()).onFirst().performTextInput("open spotify")
        rule.onAllNodes(hasSetTextAction()).onFirst().performImeAction()
        waitForText("No app matches")

        // Voice: no recognizer on this device → clear message instead of a crash.
        rule.onNode(hasContentDescription("Voice unavailable").or(hasContentDescription("Speak a command"))).performClick()
        rule.waitForIdle()

        // App drawer empty state.
        rule.onNodeWithText("Swipe up for apps").performClick()
        waitForText("No launchable apps found")
        rule.onNodeWithContentDescription("Close app drawer").performClick()

        // Ghost-Tabs + history.
        rule.onNodeWithContentDescription("Ghost-Tabs").performClick()
        waitForText("No Ghost-Tabs yet")
        rule.onNodeWithContentDescription("Close").performClick()
        rule.onNodeWithContentDescription("Command history").performClick()
        waitForText("what's the weather tomorrow")
        rule.onNodeWithContentDescription("Close history").performClick()

        // Settings: accent + start-in-car toggle.
        rule.onNodeWithContentDescription("Settings").performClick()
        waitForText("Set as default launcher")
        rule.onNodeWithText("Acid Lime").performClick()
        rule.onNodeWithText("Night-red display").performClick()
        rule.onNodeWithContentDescription("Close settings").performClick()

        // Car Mode: maps with no navigation app installed, night toggle, driving toggle, exit.
        rule.onNodeWithContentDescription("Car Mode").performClick()
        waitForText("Open Maps")
        rule.onNodeWithText("Open Maps").performScrollTo().performClick()
        waitForText("No navigation app is installed")
        rule.onNode(hasText("Day").or(hasText("Night"))).performScrollTo().performClick()
        rule.onNodeWithText("Driving").performScrollTo().performClick()
        waitForText("Parked: type a command")
        rule.onNodeWithText("Exit Car Mode").performScrollTo().performClick()
        waitForText("Swipe up for apps")

        // Survives recreation (configuration change / process-death restore path).
        rule.activityRule.scenario.recreate()
        waitForText("Swipe up for apps")
    }

    @Test
    fun voiceCommandCarModeOpensCarMode() {
        waitForText("Swipe up for apps")
        rule.onAllNodes(hasSetTextAction()).onFirst().performTextInput("car mode")
        rule.onAllNodes(hasSetTextAction()).onFirst().performImeAction()
        waitForText("Open Maps")
        // While driving there is no text entry at all.
        rule.waitUntil(5_000) { rule.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().isEmpty() }
    }
}
