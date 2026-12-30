package dev.h82.plaud.example

import androidx.activity.ComponentActivity
import androidx.annotation.StringRes
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.PlaudClient
import dev.h82.plaud.notePro
import dev.h82.plaud.testing.Bridge
import dev.h82.plaud.testing.ScanObserver
import dev.h82.plaud.testing.TestGatt
import dev.h82.plaud.testing.TestLink
import dev.h82.plaud.testing.TestingException
import java.io.File
import java.nio.file.Files
import java.util.concurrent.ConcurrentLinkedQueue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

private class MemoryStore : AccountStore {
    private var value: ByteArray? = null
    override fun read() = value?.copyOf()
    override fun write(data: ByteArray) { value = data.copyOf() }
    override fun clear() { value = null }
}

/** Replaces the radio of the phone with the link to the board. The account, the SDK and the library are the real ones. */
private class BoardEnvironment(
    private val directory: File,
    private val bridge: Bridge,
    private val url: String,
    private val token: String,
) : SessionEnvironment {
    val links = ConcurrentLinkedQueue<TestLink>()
    override val secrets = MemoryStore()
    override val requiredPermissions = emptyList<String>()
    override fun availability() = BleAvailability.AVAILABLE
    override fun retainConnection(retain: Boolean) = Unit
    override fun client(source: Source) = PlaudClient(directory.absolutePath)

    override fun scan() = flow {
        while (true) {
            // The recorder does not advertise during a connection and for a moment after it.
            val data = withContext(Dispatchers.IO) {
                try {
                    bridge.scan(1_000u, object : ScanObserver {
                        override fun unavailable() = Unit
                    })
                } catch (_: TestingException) {
                    null
                }
            }
            val advertisement = data?.let(::notePro)
            if (advertisement != null) {
                emit(RecorderCandidate(advertisement, data) {
                    val link = withContext(Dispatchers.IO) { TestLink.remote(url, token) }
                    links.add(link)
                    TestGatt(link)
                })
            }
            delay(200)
        }
    }
}

/** Counts in the time of the board, which passes slower than real time on a busy host. */
private class BoardClock(private val bridge: Bridge) {
    private var time = 0L
    private var changed = System.nanoTime()

    fun now(): Long {
        val read = JSONObject(bridge.status()).optLong("timeMs", time)
        if (read != time) {
            time = read
            changed = System.nanoTime()
        }
        check(System.nanoTime() - changed < 30_000_000_000) { "The clock of the board stopped." }
        return time
    }

    fun pass(milliseconds: Long) {
        val end = now() + milliseconds
        while (now() < end) Thread.sleep(100)
    }
}

/** An owner's session with the unmodified application of a recorder, which runs in Renode on the host. */
@RunWith(AndroidJUnit4::class)
class FirmwareOwnerTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private lateinit var session: PlaudSession
    private lateinit var clock: BoardClock
    private val state get() = session.state.value

    private fun until(step: String, condition: () -> Boolean) = try {
        val deadline = clock.now() + 90_000
        var checks = 0
        // The clock ends the wait. It comes with the whole log of the board, so read it only sometimes.
        compose.waitUntil(3_600_000) {
            condition().also { done ->
                if (!done && ++checks % 20 == 0) check(clock.now() < deadline) { "The step took too long." }
            }
        }
    } catch (error: Throwable) {
        val issue = state.issue?.let(compose.activity::getString)
        val transfer = state.transferIssue?.let(compose.activity::getString)
        throw AssertionError("$step: ${state.stage}, ${state.link}, ${state.status?.phase}, $issue, $transfer", error)
    }

    private fun tap(@StringRes label: Int) {
        val button = hasText(compose.activity.getString(label)) and hasClickAction() and isEnabled()
        until("Tap ${compose.activity.resources.getResourceEntryName(label)}") {
            compose.onAllNodes(button).fetchSemanticsNodes().size == 1
        }
        compose.onNode(button).performScrollTo().performClick()
    }

    @Test
    fun ownerOperatesTheVendorApplication() {
        val arguments = InstrumentationRegistry.getArguments()
        val folder = arguments.getString("ownerFiles")
        assumeTrue("Run tools/test-mobile.py with --firmware.", folder != null)
        val url = checkNotNull(arguments.getString("gattUrl"))
        val token = checkNotNull(arguments.getString("gattToken"))
        val directory = Files.createTempDirectory(compose.activity.cacheDir.toPath(), "firmware").toFile()
        val bridge = Bridge(url, token)
        clock = BoardClock(bridge)
        val environment = BoardEnvironment(directory, bridge, url, token)
        fun board(method: String, params: String = "{}") = assertEquals("null", bridge.command(method, params))
        compose.runOnUiThread {
            session = PlaudSession(compose.activity.application, environment)
            session.visible(true)
        }
        compose.setContent { PlaudApp(session) }
        try {
            until("Start") { state.stage == Stage.WELCOME && !state.working }
            tap(R.string.sign_in)
            until("Open the form") { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size == 3 }
            listOf("email", "password", "key").forEachIndexed { index, name ->
                compose.onAllNodes(hasSetTextAction())[index].performScrollTo()
                    .performTextInput(File(folder, name).readText().trim())
            }
            tap(R.string.sign_in)
            until("Sign in") { state.stage == Stage.CHOOSE && state.nearby.isNotEmpty() && !state.working }
            val found = state.nearby.single().advertisement
            assertTrue(found.bound == true)
            val name = compose.activity.getString(R.string.nearby_name, found.serial.takeLast(4))
            compose.onNode(hasText(name, substring = true) and hasClickAction()).performScrollTo().performClick()
            until("Connect") { state.connected && state.idle && state.listLoaded }
            assertEquals(67585u, state.status?.firmware)
            assertEquals(80u, state.status?.battery)
            assertTrue(state.recordings.isEmpty())

            tap(R.string.record)
            until("Record") { state.status?.phase == "recording" }
            val first = checkNotNull(state.status).sessionId
            tap(R.string.monitor)
            until("Listen") { state.listening }
            // The application sends a batch of live audio each second.
            clock.pass(4_000)
            assertTrue(state.listening)
            assertNull(state.issue)
            tap(R.string.stop_listening)
            until("Stop listening") { !state.listening }
            tap(R.string.pause)
            until("Pause") { state.status?.phase == "paused" }
            tap(R.string.resume)
            until("Resume") { state.status?.phase == "recording" }
            tap(R.string.stop)
            until("Download the first recording") { state.idle && first in state.verified && !state.downloading }

            board("press_record")
            until("Record with the button") { state.status?.phase == "recording" }
            val second = checkNotNull(state.status).sessionId
            // The application deletes a recording of less than about a second.
            clock.pass(3_000)
            board("press_record")
            until("Download the second recording") {
                state.idle && state.verified == setOf(first, second) && !state.downloading
            }
            assertTrue(state.recordings.all { File(checkNotNull(it.playbackPath)).length() > 0 })

            compose.runOnUiThread { session.deleteFromDevice(listOf(first)) }
            until("Delete") { !state.working && state.recordings.single { it.sessionId == first }.onDevice.not() }
            assertTrue(state.recordings.single { it.sessionId == second }.onDevice)
            compose.runOnUiThread { session.renameDevice("Desk recorder") {} }
            until("Rename") { state.status?.name == "Desk recorder" }
            board("set_charging", """{"on":true}""")
            until("Charge") { state.status?.charging == true }

            board("drop_link")
            until("Notice the lost connection") { !state.connected }
            until("Reconnect") { state.connected && state.idle && second in state.verified }
            assertEquals("Desk recorder", state.status?.name)
            assertEquals(2, environment.links.size)

            compose.runOnUiThread { session.signOut() }
            until("Sign out") { state.stage == Stage.WELCOME && !state.working }
            assertNull(environment.secrets.read())
            val log = bridge.status()
            assertFalse("The application needs a ROM service.", "rom: missing" in log)
        } finally {
            runBlocking(Dispatchers.Main.immediate) { withTimeout(30_000) { session.close() } }
            environment.links.forEach { it.destroy() }
            bridge.destroy()
            directory.deleteRecursively()
        }
    }
}
