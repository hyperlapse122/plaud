package dev.h82.plaud.example

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.h82.plaud.Advertisement
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.BleUnavailableException
import dev.h82.plaud.DeviceStatus
import dev.h82.plaud.Gatt
import dev.h82.plaud.PlaudClient
import dev.h82.plaud.PlaudException
import dev.h82.plaud.testing.TestGatt
import dev.h82.plaud.testing.TestLink
import java.io.File
import java.io.IOException
import java.nio.file.Files
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

private const val SERIAL = "8810000000000001"

private class Vault : AccountStore {
    var locked = false
    var value: ByteArray? = null
    override fun read(): ByteArray? {
        if (locked) throw IOException("Locked")
        return value?.copyOf()
    }
    override fun write(data: ByteArray) { value = data.copyOf() }
    override fun clear() { value = null }
}

// Only the account service, vault and phone are synthetic. The SDK exchanges
// v20 frames with a fresh Note Pro model and writes to a per-test library.
private class Lab(private val directory: File) : SessionEnvironment {
    override val secrets = Vault()
    override val requiredPermissions = emptyList<String>()
    override fun availability() = BleAvailability.AVAILABLE
    override fun retainConnection(retain: Boolean) = Unit
    var scanFailure: BleAvailability? = null
    var signInFailure: String? = null
    var bound = true
    var scans = 0
    var opens = 0
    var wrongOpens = 0
    var registrationApproved: Boolean? = null
    var opening: CompletableDeferred<Unit>? = null
    var failHandshake = false
    var otherOwner = false
    val links = mutableListOf<TestLink>()
    val otherSeen = CompletableDeferred<Unit>()
    val showOwner = CompletableDeferred<Unit>()

    override fun scan() = flow {
        scans++
        scanFailure?.let { throw BleUnavailableException(it) }
        val ad = Advertisement(SERIAL, 881u, 67585u, bound)
        emit(RecorderCandidate(ad.copy(serial = "8810000000009999"), byteArrayOf()) {
            wrongOpens++
            error("Opened a different recorder")
        })
        otherSeen.complete(Unit)
        showOwner.await()
        emit(RecorderCandidate(ad, byteArrayOf(1)) {
            opens++
            opening?.let { withContext(NonCancellable) { it.await() } }
            val account = if (otherOwner) "other" else "simulated-account"
            val link = TestLink.local("""{"accountId":"$account","recordingSeconds":[3,8]}""")
            links.add(link)
            if (failHandshake && opens == 1) link.disconnect()
            TestGatt(link)
        })
    }

    override fun client(source: Source): PlaudClient = object : PlaudClient(directory.absolutePath) {
        private var serial: String? = null
        private var connectedOnce = false
        override fun signIn(email: String, password: String, responseKey: String) {
            check(email == "person@example.test" && password == "example-password" && responseKey == "example-key")
            signInFailure?.let { throw PlaudException.Account(it) }
        }
        override fun savedSerial() = serial
        override fun exportSecrets() = (serial ?: "signed-in").encodeToByteArray()
        override fun restoreSecrets(data: ByteArray) {
            serial = data.decodeToString().takeUnless { it == "signed-in" }
        }
        override fun recordings() = if (connectedOnce) super.recordings() else emptyList()
        override fun connect(link: Gatt, manufacturerData: ByteArray, allowRegistration: Boolean): DeviceStatus {
            check(manufacturerData.contentEquals(byteArrayOf(1)))
            registrationApproved = allowRegistration
            if (!bound && !allowRegistration) throw PlaudException.RegistrationRequired()
            return connectTest(link).also {
                connectedOnce = true
                serial = SERIAL
            }
        }
    }
}

@RunWith(AndroidJUnit4::class)
class OwnerSessionTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val directory by lazy { Files.createTempDirectory(compose.activity.cacheDir.toPath(), "owner").toFile() }
    private val lab by lazy { Lab(directory) }
    private lateinit var session: PlaudSession
    private val state get() = session.state.value

    private fun start(saved: Boolean = true, advertise: Boolean = true) {
        if (advertise) lab.showOwner.complete(Unit)
        if (saved) lab.secrets.write(SERIAL.encodeToByteArray())
        compose.runOnUiThread {
            session = PlaudSession(compose.activity.application, lab)
            session.visible(true)
        }
        compose.setContent { PlaudApp(session) }
    }

    @After
    fun release() {
        if (!::session.isInitialized) return
        lab.opening?.complete(Unit)
        runBlocking(Dispatchers.Main.immediate) { withTimeout(15_000) { session.close() } }
        lab.links.forEach { it.destroy() }
        directory.deleteRecursively()
    }

    private fun until(condition: () -> Boolean) = compose.waitUntil(18_000, condition)
    private fun label(id: Int) = compose.activity.getString(id)
    private fun button(id: Int) = compose.onNode(hasText(label(id)) and hasClickAction())

    private fun submitForm() {
        until { state.stage == Stage.WELCOME && !state.working }
        button(R.string.sign_in).performClick()
        until { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size == 3 }
        listOf("person@example.test", "example-password", "example-key").forEachIndexed { index, value ->
            compose.onAllNodes(hasSetTextAction())[index].performScrollTo().performTextInput(value)
        }
        button(R.string.sign_in).performScrollTo().performClick()
    }

    private fun chooseRecorder() {
        until { state.nearby.size == 2 && !state.working }
        val name = compose.activity.getString(R.string.nearby_name, "0001")
        compose.onNode(hasText(name, substring = true) and hasClickAction()).performScrollTo().performClick()
    }

    private fun expectLibrary() {
        until { state.connected && !state.downloading && state.verified.size == 2 }
        val status = checkNotNull(state.status)
        assertEquals(Stage.READY, state.stage)
        assertEquals("Plaud Note Pro", status.name)
        assertEquals(67585u, status.firmware)
        assertEquals(82u, status.battery)
        assertFalse(status.charging)
        assertEquals(listOf(8u, 3u), state.recordings.map { it.seconds })
        assertTrue(state.recordings.all { it.onDevice && it.downloaded && File(checkNotNull(it.playbackPath)).length() > 0 })
        val detail = compose.activity.getString(R.string.connected_battery, label(R.string.link_connected),
            compose.activity.getString(R.string.percent_value, 82))
        compose.onNodeWithText(detail).assertIsDisplayed()
    }

    @Test
    fun firstSignInChoosesRecorderAndDownloadsAudio() {
        start(saved = false)
        submitForm()
        until { state.stage == Stage.CHOOSE }
        assertEquals("signed-in", lab.secrets.read()?.decodeToString())
        chooseRecorder()
        expectLibrary()
        assertEquals(false, lab.registrationApproved)
        assertEquals(SERIAL, lab.secrets.read()?.decodeToString())
    }

    @Test
    fun registrationRequiresConsentBeforeOpening() {
        lab.bound = false
        start(saved = false)
        submitForm()
        chooseRecorder()
        compose.onNodeWithText(label(R.string.register_title)).assertIsDisplayed()
        assertEquals(0, lab.opens)
        button(R.string.register).performClick()
        expectLibrary()
        assertEquals(true, lab.registrationApproved)
    }

    @Test
    fun rejectedPasswordAndOfflineRequestStayOnTheForm() {
        lab.signInFailure = "Plaud returned HTTP status 401"
        start(saved = false)
        submitForm()
        until { !state.working && state.issue == R.string.problems_wrong_password }
        compose.onNodeWithText(label(R.string.problems_wrong_password)).performScrollTo().assertIsDisplayed()
        lab.signInFailure = "Could not send the request or read the Plaud response"
        button(R.string.sign_in).performScrollTo().performClick()
        until { !state.working && state.issue == R.string.problems_offline }
        compose.onNodeWithText(label(R.string.problems_offline)).performScrollTo().assertIsDisplayed()
        assertEquals(3, compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().size)
        assertNull(lab.secrets.read())
        assertEquals(0, lab.scans)
    }

    @Test
    fun retryUnlockRestoresOnlyTheSavedRecorder() {
        lab.secrets.locked = true
        start(advertise = false)
        until { state.stage == Stage.FAILED && !state.working }
        assertEquals(0, lab.scans)
        lab.secrets.locked = false
        button(R.string.try_again).performClick()
        until { lab.otherSeen.isCompleted }
        assertEquals(LinkState.SEARCHING, state.link)
        assertEquals(0, lab.wrongOpens)
        lab.showOwner.complete(Unit)
        expectLibrary()
        assertEquals(1, lab.opens)
    }

    @Test
    fun closingDuringStartupNeverScansForTheSavedRecorder() {
        lab.secrets.write(SERIAL.encodeToByteArray())
        runBlocking(Dispatchers.Main.immediate) {
            session = PlaudSession(compose.activity.application, lab)
            session.visible(true)
            withTimeout(15_000) { session.close() }
        }
        assertEquals(0, lab.scans)
        assertEquals(0, lab.opens)
        assertEquals(LinkState.OFF, state.link)
    }

    @Test
    fun permissionRefusalSurvivesWakeUntilExplicitConnect() {
        lab.scanFailure = BleAvailability.PERMISSION_REQUIRED
        start()
        until { state.link == LinkState.OFF && state.issue == R.string.problems_bluetooth_denied }
        compose.runOnIdle { session.visible(false); session.visible(true) }
        assertEquals(1, lab.scans)
        lab.scanFailure = null
        button(R.string.connect).performClick()
        expectLibrary()
        assertEquals(2, lab.scans)
    }

    @Test
    fun poweredOffExplainsTheWaitAndResumesWhenEnabled() {
        lab.scanFailure = BleAvailability.BLUETOOTH_OFF
        start()
        until { state.link == LinkState.WAITING && state.issue == R.string.problems_bluetooth_off }
        lab.scanFailure = null
        compose.runOnUiThread { session.visible(true) }
        expectLibrary()
    }

    @Test
    fun aBrokenHandshakeReconnects() {
        lab.failHandshake = true
        start()
        until { state.link == LinkState.WAITING }
        expectLibrary()
        assertEquals(2, lab.opens)
    }

    @Test
    fun accountRejectionStopsAutomaticReconnects() {
        lab.otherOwner = true
        start()
        until { state.link == LinkState.OFF && state.issue == R.string.problems_account_rejected }
        compose.runOnIdle { session.visible(true) }
        assertEquals(2, lab.opens)
        assertTrue(state.recordings.isEmpty())
    }

    @Test
    fun replacementWaitsForPendingOpenToClose() {
        val gate = CompletableDeferred<Unit>()
        lab.opening = gate
        start()
        until { lab.opens == 1 }
        compose.runOnIdle {
            repeat(2) {
                session.disconnect()
                session.connect()
            }
        }
        compose.waitForIdle()
        assertEquals(1, lab.scans)
        gate.complete(Unit)
        expectLibrary()
        assertEquals(2, lab.opens)
        assertFalse(lab.links.first().write(byteArrayOf(1)))
    }
}
