package dev.h82.plaud.example

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertTrue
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
        val session = (compose.activity.application as PlaudApplication).session
        compose.waitUntil(20_000) {
            val state = session.state.value
            state.listLoaded && state.verified.isNotEmpty() && !state.downloading
        }
        val initial = session.state.value.recordings.filter { it.onDevice }.map { it.sessionId }.toSet()
        click(R.string.record)
        waitFor(R.string.pause)
        val recorded = checkNotNull(session.state.value.status).sessionId
        assertTrue(recorded !in initial)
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

        compose.waitUntil(20_000) {
            val state = session.state.value
            state.idle && !state.downloading && recorded in state.verified
        }
        val onDevice = { session.state.value.recordings.filter { it.onDevice }.map { it.sessionId }.toSet() }
        assertEquals(initial + recorded, onDevice())
        val local = session.state.value.recordings.first { it.sessionId == recorded }
        val audio = File(checkNotNull(local.playbackPath))
        val original = audio.readBytes()
        assertTrue(original.isNotEmpty())
        compose.runOnUiThread { session.renameRecording(recorded, "Session test") {} }
        compose.waitUntil(15_000) {
            val state = session.state.value
            !state.working && state.recordings.any { it.sessionId == recorded && it.title == "Session test" }
        }
        compose.onNodeWithText("Session test").performScrollTo().performClick()
        waitFor(R.string.delete_from_device)
        compose.onNodeWithText(label(R.string.delete_from_device)).performScrollTo().performClick()
        compose.onNodeWithText(label(R.string.delete_from_device_title)).assertIsDisplayed()
        assertEquals(initial + recorded, onDevice())
        click(R.string.delete)
        compose.waitUntil(15_000) { !session.state.value.working && recorded !in onDevice() }
        assertEquals(initial, onDevice())
        val retained = session.state.value.recordings.single { it.sessionId == recorded }
        assertTrue(retained.downloaded)
        assertEquals("Session test", retained.title)
        assertArrayEquals(original, File(checkNotNull(retained.playbackPath)).readBytes())

        compose.onNodeWithContentDescription(label(R.string.back)).performClick()
        waitFor(R.string.record)
        selectTab(R.string.device)
        waitFor(R.string.serial_number)
        compose.onNodeWithText(label(R.string.serial_number)).assertIsDisplayed()
        selectTab(R.string.settings)
        waitFor(R.string.auto_download)
        compose.onNodeWithText(label(R.string.trash_empty)).assertDoesNotExist()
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
