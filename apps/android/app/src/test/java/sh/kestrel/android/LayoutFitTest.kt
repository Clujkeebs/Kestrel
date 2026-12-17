package sh.kestrel.android

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every tappable thing on every screen must have real size on the screens Kestrel targets:
 * small phones, normal phones, tablets and the short landscape displays of car AI boxes.
 * Catches layouts that squash buttons to zero height when space runs out.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE) // real text measurement, so widths are meaningful
class LayoutFitTest {

    @get:Rule
    val rule = createAndroidComposeRule<MainActivity>()

    private fun waitForText(text: String) {
        rule.waitUntil(5_000) { rule.onAllNodesWithText(text, substring = true).fetchSemanticsNodes().isNotEmpty() }
    }

    private fun SemanticsNodeInteractionsProvider.assertNoCollapsedTargets(where: String, minDp: Float = 40f) {
        rule.waitForIdle()
        val density = rule.activity.resources.displayMetrics.density
        val root = onAllNodes(androidx.compose.ui.test.isRoot()).fetchSemanticsNodes().first()
        val bad = mutableListOf<String>()
        fun walk(n: SemanticsNode) {
            if (n.config.contains(SemanticsActions.OnClick)) {
                val w = n.size.width / density
                val h = n.size.height / density
                if (w < minDp || h < minDp) {
                    val label = n.config.getOrElseNullable(androidx.compose.ui.semantics.SemanticsProperties.ContentDescription) { null }
                        ?: n.config.getOrElseNullable(androidx.compose.ui.semantics.SemanticsProperties.Text) { null }?.map { t -> t.text }
                    bad += "$label ${w}x${h}dp"
                }
            }
            n.children.forEach(::walk)
        }
        walk(root)
        assertTrue("$where has collapsed touch targets:\n" + bad.joinToString("\n"), bad.isEmpty())
    }

    private fun visitAll() {
        waitForText("Swipe up for apps")
        rule.assertNoCollapsedTargets("Home")
        rule.onNodeWithContentDescription("Settings").performClick()
        waitForText("Set as default launcher")
        rule.assertNoCollapsedTargets("Settings")
        rule.onNodeWithContentDescription("Close settings").performClick()
        rule.onNodeWithContentDescription("Car Mode").performClick()
        waitForText("Exit Car Mode")
        // Car Mode promises 76dp targets.
        rule.assertNoCollapsedTargets("Car Mode", minDp = 76f)
    }

    @Test @Config(qualifiers = "w320dp-h470dp-mdpi") fun smallPhone() = visitAll()
    @Test @Config(qualifiers = "w411dp-h891dp-xxhdpi") fun phone() = visitAll()
    @Test @Config(qualifiers = "w891dp-h411dp-land-xxhdpi") fun phoneLandscape() = visitAll()
    @Test @Config(qualifiers = "w853dp-h480dp-land-hdpi") fun carBox720p() = visitAll()
    @Test @Config(qualifiers = "w800dp-h480dp-land-mdpi") fun carBox800x480() = visitAll()
    @Test @Config(qualifiers = "w1280dp-h800dp-land-mdpi") fun tablet() = visitAll()
}
