package dev.h82.plaud.example

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ExampleNavigationTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun usesTheLocalRecorderAndOpensEachTab() {
        waitFor(R.string.try_simulator)
        click(R.string.try_simulator)
        waitFor(R.string.record)
        click(R.string.record)
        waitFor(R.string.pause)
        click(R.string.monitor)
        waitFor(R.string.stop_listening)
        click(R.string.stop_listening)
        waitFor(R.string.monitor)
        click(R.string.pause)
        waitFor(R.string.resume)
        click(R.string.resume)
        waitFor(R.string.pause)
        click(R.string.stop)
        waitFor(R.string.record)

        selectTab(R.string.device)
        waitFor(R.string.serial_number)
        compose.onNodeWithText(label(R.string.serial_number)).assertIsDisplayed()
        selectTab(R.string.settings)
        waitFor(R.string.auto_download)
        compose.onNode(hasText(label(R.string.trash)) and hasClickAction()).performClick()
        waitFor(R.string.trash_empty)
        compose.onNodeWithText(label(R.string.trash_empty)).assertIsDisplayed()
    }

    private fun selectTab(resource: Int) {
        compose.onNode(hasText(label(resource)) and hasClickAction()).performClick()
    }

    private fun click(resource: Int) {
        compose.onNodeWithText(label(resource)).performClick()
    }

    private fun waitFor(resource: Int) {
        compose.waitUntil(timeoutMillis = 15_000) {
            compose.onAllNodesWithText(label(resource)).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun label(resource: Int): String = compose.activity.getString(resource)
}
