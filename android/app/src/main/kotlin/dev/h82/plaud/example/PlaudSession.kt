package dev.h82.plaud.example

import android.app.Application
import android.content.Intent
import android.os.SystemClock
import androidx.annotation.StringRes
import androidx.core.content.edit
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.BleUnavailableException
import dev.h82.plaud.DeviceStatus
import dev.h82.plaud.Gatt
import dev.h82.plaud.PlaudClient
import dev.h82.plaud.PlaudException
import dev.h82.plaud.Progress
import dev.h82.plaud.Recording
import dev.h82.plaud.testing.TestGatt
import dev.h82.plaud.testing.TestLink
import java.io.IOException
import java.net.URI
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

internal enum class Stage { STARTING, FAILED, WELCOME, CHOOSE, READY }
internal enum class LinkState(@get:StringRes val label: Int) {
    OFF(R.string.link_off), SEARCHING(R.string.link_searching), CONNECTING(R.string.link_connecting),
    CONNECTED(R.string.link_connected), WAITING(R.string.link_waiting),
}
internal enum class Source { REAL, LOCAL, REMOTE }

internal data class SessionState(
    val stage: Stage = Stage.STARTING,
    val source: Source = Source.REAL,
    val serial: String? = null,
    val availability: BleAvailability = BleAvailability.AVAILABLE,
    val scanning: Boolean = false,
    val nearby: List<RecorderCandidate> = emptyList(),
    val link: LinkState = LinkState.OFF,
    val status: DeviceStatus? = null,
    val statusAt: Long = 0,
    val recordings: List<Recording> = emptyList(),
    val verified: Set<UInt> = emptySet(),
    val policyAutoDownload: Boolean = true,
    val working: Boolean = false,
    val downloading: Boolean = false,
    val listening: Boolean = false,
    val progress: Progress? = null,
    val listLoaded: Boolean = false,
    @get:StringRes val issue: Int? = null,
    @get:StringRes val transferIssue: Int? = null,
) {
    val idle get() = status?.phase == "idle"
    val connected get() = link == LinkState.CONNECTED
}

private sealed interface Connection {
    data class Physical(val serial: String, val first: RecorderCandidate? = null, val register: Boolean = false) : Connection
    data object Local : Connection
    class Remote(val endpoint: URI, val token: String) : Connection
}

internal class PlaudSession(
    private val app: Application,
    private val environment: SessionEnvironment = PhoneEnvironment(app),
) {
    val requiredPermissions get() = environment.requiredPermissions
    private val lifetime = SupervisorJob()
    private val scope = CoroutineScope(lifetime + Dispatchers.Main.immediate)
    private val operations = Mutex()
    private val secrets = environment.secrets
    private val prefs = app.getSharedPreferences("plaud-preferences", Application.MODE_PRIVATE)
    private val mutable = MutableStateFlow(SessionState())
    val state: StateFlow<SessionState> = mutable
    private var client: PlaudClient? = null
    private var desired: Connection? = null
    private var activeTransport: Gatt? = null
    private var testLink: TestLink? = null
    private var connectJob: Job? = null
    private var scanJob: Job? = null
    private var transferJob: Job? = null
    private var monitorJob: Job? = null
    private var livePlayback: LivePlayback? = null
    private var commandJob: Job? = null
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private var visible = false
    private var retained = false
    private var manuallyDisconnected = false
    private var autoPaused = false

    init { initialize() }

    suspend fun close() {
        disconnect()
        lifetime.cancelAndJoin()
        withContext(Dispatchers.IO) { client?.destroy() }
        client = null
    }

    fun initialize() {
        action(R.string.start_failed) {
            mutable.update { it.copy(stage = Stage.STARTING) }
            try {
                val (restored, saved, signedIn) = withContext(Dispatchers.IO) {
                    val next = environment.client(Source.REAL)
                    try {
                        val data = secrets.read()
                        try {
                            if (data != null) next.restoreSecrets(data)
                            Triple(next, next.savedSerial(), data != null)
                        } finally {
                            data?.fill(0)
                        }
                    } catch (error: Exception) {
                        next.destroy()
                        throw error
                    }
                }
                val previous = client
                client = restored
                withContext(Dispatchers.IO) { previous?.destroy() }
                mutable.update {
                    it.copy(
                        stage = if (saved != null) Stage.READY else if (signedIn) Stage.CHOOSE else Stage.WELCOME,
                        serial = saved,
                        availability = environment.availability(),
                        policyAutoDownload = prefs.getBoolean("auto-download", true),
                    )
                }
                if (signedIn) updateLibrary()
                if (saved != null && visible && !manuallyDisconnected) connect()
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                mutable.update { it.copy(stage = Stage.FAILED) }
                throw error
            }
        }
    }

    fun visible(isVisible: Boolean) {
        visible = isVisible
        if (!isVisible) {
            stopScan()
            if (!retained && desired is Connection.Physical) {
                stopConnection()
            }
            return
        }
        val availability = readAvailability()
        val snapshot = state.value
        if (snapshot.stage == Stage.CHOOSE && availability == BleAvailability.AVAILABLE) scan()
        if (snapshot.stage == Stage.READY && snapshot.source == Source.REAL &&
            snapshot.serial != null && !manuallyDisconnected && !snapshot.connected &&
            availability == BleAvailability.AVAILABLE
        ) {
            if (desired != null) startForeground()
            connect()
        }
    }

    fun readAvailability(): BleAvailability {
        val level = environment.availability()
        mutable.update { it.copy(availability = level) }
        return level
    }

    fun foregroundServiceChanged(active: Boolean) {
        retained = active
        if (!active && !visible && desired is Connection.Physical) stopConnection()
    }

    fun clearIssue() = mutable.update { it.copy(issue = null) }

    fun signIn(email: String, password: String, key: String) {
        if (key.isBlank()) {
            mutable.update { it.copy(issue = R.string.response_key_note) }
            return
        }
        action(R.string.problems_server) {
            if (state.value.source != Source.REAL) {
                connectJob?.join()
                replaceClient(withContext(Dispatchers.IO) { environment.client(Source.REAL) })
            }
            call {
                try {
                    signIn(email.trim(), password, key.trim())
                } catch (error: PlaudException.Account) {
                    val detail = error.reason.lowercase()
                    val http = detail.substringAfterLast("http status ", "").toIntOrNull()
                    if ("refused the request with status" in detail || (http != null && http in 400..499)) {
                        throw AppProblem(R.string.problems_wrong_password)
                    }
                    if ("response key" in detail) throw AppProblem(R.string.response_key_invalid)
                    throw error
                }
                saveSecrets(this)
            }
            mutable.update { it.copy(stage = Stage.CHOOSE, source = Source.REAL) }
            updateLibrary()
            if (visible && readAvailability() == BleAvailability.AVAILABLE) scan()
        }
    }

    fun scan() {
        if (state.value.stage != Stage.CHOOSE || desired != null || scanJob?.isActive == true) return
        if (readAvailability() != BleAvailability.AVAILABLE) return
        scanJob = scope.launch {
            mutable.update { it.copy(scanning = true, nearby = emptyList(), issue = null) }
            try {
                withTimeoutOrNull(SCAN_MS) {
                    environment.scan().collect { device ->
                        mutable.update { current ->
                            val latest = current.nearby.associateBy { it.advertisement.serial }.toMutableMap()
                            latest[device.advertisement.serial] = device
                            current.copy(nearby = latest.values.toList())
                        }
                    }
                }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                mutable.update { it.copy(issue = problem(error, R.string.device_link_issue)) }
            } finally {
                mutable.update { it.copy(scanning = false) }
            }
        }
    }

    fun stopScan() { scanJob?.cancel() }

    fun choose(device: RecorderCandidate, register: Boolean) {
        if (state.value.stage != Stage.CHOOSE || desired != null || readAvailability() != BleAvailability.AVAILABLE) return
        val scan = scanJob
        stopScan()
        startConnection(Connection.Physical(device.advertisement.serial, device, register), scan)
    }

    fun useLocal() = useTest(Source.LOCAL, Connection.Local)

    fun useBridge(url: String, token: String) {
        val endpoint = parseBridgeEndpoint(url)
        if (endpoint == null || token.isBlank()) {
            mutable.update { it.copy(issue = R.string.bridge_invalid) }
            return
        }
        useTest(Source.REMOTE, Connection.Remote(endpoint, token))
    }

    private fun useTest(source: Source, connection: Connection) {
        if (state.value.stage != Stage.WELCOME || desired != null) return
        action(if (source == Source.REMOTE) R.string.bridge_failed else R.string.device_link_issue) {
            connectJob?.join()
            val next = withContext(Dispatchers.IO) { environment.client(source) }
            replaceClient(next)
            mutable.update { it.copy(source = source, recordings = emptyList(), verified = emptySet()) }
            startConnection(connection)
        }
    }

    fun connect() {
        if (state.value.stage != Stage.READY) return
        manuallyDisconnected = false
        if (desired != null) {
            wake.trySend(Unit)
            return
        }
        if (state.value.source == Source.REAL) {
            val serial = state.value.serial ?: return
            if (readAvailability() != BleAvailability.AVAILABLE) return
            startConnection(Connection.Physical(serial))
        } else {
            testChoice?.let { startConnection(it) }
        }
    }

    fun disconnect() {
        manuallyDisconnected = true
        stopConnection()
    }

    private fun stopConnection() {
        desired = null
        connectJob?.cancel()
        interruptTransfer()
        stopMonitoring()
        closeTransport()
        mutable.update { it.copy(link = LinkState.OFF, status = null, verified = emptySet()) }
        environment.retainConnection(false)
    }

    private var testChoice: Connection? = null

    private fun startConnection(choice: Connection, priorScan: Job? = null) {
        if (choice is Connection.Physical && visible) startForeground()
        if (choice !is Connection.Physical) testChoice = choice
        desired = choice
        manuallyDisconnected = false
        autoPaused = false
        while (wake.tryReceive().isSuccess) Unit
        val previous = connectJob
        previous?.cancel()
        mutable.update { it.copy(link = LinkState.CONNECTING, issue = null, transferIssue = null) }
        connectJob = scope.launch {
            // A replacement may itself be cancelled before its predecessor finishes opening.
            withContext(NonCancellable) {
                previous?.join()
                priorScan?.join()
            }
            keepConnected(choice)
        }
    }

    private fun startForeground() {
        if (!visible || retained) return
        try {
            environment.retainConnection(true)
        } catch (_: IllegalStateException) {
            mutable.update { it.copy(issue = R.string.foreground_unavailable) }
        } catch (_: SecurityException) {
            mutable.update { it.copy(issue = R.string.foreground_unavailable) }
        }
    }

    private suspend fun keepConnected(choice: Connection) {
        var first = (choice as? Connection.Physical)?.first
        var failures = 0
        var accountRefusals = 0
        while (desired === choice) {
            var connected = false
            try {
                when (choice) {
                    is Connection.Physical -> {
                        val device = first ?: find(choice.serial)
                        mutable.update { it.copy(link = LinkState.CONNECTING) }
                        val gatt = device.open()
                        activeTransport = gatt
                        val status = call {
                            val current = connect(gatt, device.manufacturerData, first != null && choice.register)
                            saveSecrets(this)
                            current
                        }
                        mutable.update { it.copy(serial = choice.serial) }
                        updateStatus(status)
                    }
                    Connection.Local -> {
                        openTest { TestLink.local(LOCAL_OPTIONS) }
                        mutable.update { it.copy(serial = LOCAL_SERIAL) }
                    }
                    is Connection.Remote -> openTest { TestLink.remote(choice.endpoint.toString(), choice.token) }
                }
                first = null
                connected = true
                failures = 0
                accountRefusals = 0
                mutable.update { it.copy(stage = Stage.READY, link = LinkState.CONNECTED, issue = null) }
                refreshLibrary()
                maybeAutoDownload()
                pollDevice()
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                if (desired !== choice) return
                val fallback = when (choice) {
                    is Connection.Remote -> R.string.bridge_failed
                    else -> R.string.device_link_issue
                }
                val message = problem(error, fallback)
                if (choice is Connection.Physical) readAvailability()
                accountRefusals = if (message == R.string.problems_account_rejected) accountRefusals + 1 else 0
                first = null
                val setupFailed = !connected && state.value.stage != Stage.READY
                val stop = setupFailed || message == R.string.problems_bluetooth_denied ||
                    message == R.string.problems_bluetooth_missing || accountRefusals >= 2 ||
                    message == R.string.problems_bound_elsewhere ||
                    message == R.string.problems_sign_in_expired
                mutable.update { it.copy(link = if (stop) LinkState.OFF else LinkState.WAITING, status = null, verified = emptySet(), issue = message) }
                if (stop) {
                    if (!setupFailed && message in setOf(
                            R.string.problems_bluetooth_denied,
                            R.string.problems_account_rejected,
                            R.string.problems_bound_elsewhere,
                            R.string.problems_sign_in_expired,
                        )
                    ) manuallyDisconnected = true
                    desired = null
                    environment.retainConnection(false)
                    return
                }
            } finally {
                interruptTransfer()
                val monitoring = stopMonitoring()
                val transport = activeTransport
                val test = testLink
                activeTransport = null
                testLink = null
                withContext(NonCancellable + Dispatchers.IO) {
                    transport?.disconnect()
                    monitoring?.join()
                    operations.withLock { client?.disconnect() }
                    test?.destroy()
                }
            }
            if (desired !== choice) return
            val retryWait = RETRY_MS[failures.coerceAtMost(RETRY_MS.lastIndex)]
            failures++
            withTimeoutOrNull(retryWait) { wake.receive() }
            if (choice is Connection.Physical && !visible && !retained) {
                desired = null
                mutable.update { it.copy(link = LinkState.OFF, status = null) }
            }
        }
    }

    private suspend fun find(serial: String): RecorderCandidate {
        mutable.update { it.copy(link = LinkState.SEARCHING) }
        return withTimeoutOrNull(SCAN_MS) { environment.scan().first { it.advertisement.serial == serial } }
            ?: throw AppProblem(R.string.problems_device_not_found)
    }

    private suspend fun openTest(open: () -> TestLink) {
        val test = withContext(Dispatchers.IO) { open() }
        testLink = test
        val gatt = TestGatt(test)
        activeTransport = gatt
        updateStatus(call { connectTest(gatt) })
    }

    private suspend fun pollDevice() {
        var nextBattery = SystemClock.elapsedRealtime() + BATTERY_MS
        while (desired != null) {
            if (transferJob?.isCompleted == false || commandJob?.isActive == true) {
                delay(POLL_DELAY_MS)
                continue
            }
            val polled = if (SystemClock.elapsedRealtime() >= nextBattery) {
                nextBattery = SystemClock.elapsedRealtime() + BATTERY_MS
                call { refresh() }
            } else {
                call { poll(250u) }
            }
            val previous = state.value.status
            if (polled != null) {
                if (polled.phase != "recording") stopMonitoring()?.join()
                updateStatus(polled)
                if (polled.phase == "idle" && previous?.phase != "idle") {
                    refreshLibrary()
                    maybeAutoDownload()
                }
            }
            delay(POLL_DELAY_MS)
        }
    }

    private fun closeTransport() {
        val link = activeTransport ?: return
        scope.launch(Dispatchers.IO) { link.disconnect() }
    }

    fun refresh() {
        action(R.string.data_error) {
            if (state.value.connected) updateStatus(call { refresh() })
            updateLibrary()
            maybeAutoDownload()
        }
    }

    fun startRecord() = recorder { startRecording() }
    fun pauseRecord() = recorder { pauseRecording() }
    fun resumeRecord() = recorder { resumeRecording() }
    fun stopRecord() = recorder { stopRecording() }

    private fun recorder(operation: PlaudClient.() -> DeviceStatus) {
        if (!state.value.connected) return
        action(R.string.problems_microphone_failed) {
            interruptTransfer()?.join()
            stopMonitoring()?.join()
            updateStatus(call(operation))
            if (state.value.idle) {
                refreshLibrary()
                maybeAutoDownload()
            }
        }
    }

    fun pressTestButton() {
        val test = testLink ?: return
        action(R.string.device_link_issue) {
            withContext(Dispatchers.IO) {
                test.command("press_record", "{}")
            }
        }
    }

    fun renameDevice(name: String, completed: () -> Unit) {
        val normalized = name.trim()
        if (normalized.toByteArray(Charsets.UTF_8).size > 31) {
            mutable.update { it.copy(issue = R.string.problems_name_too_long) }
            return
        }
        action(R.string.save_failed) {
            updateStatus(call { setDeviceName(normalized) })
            completed()
        }
    }

    fun batteryMode(mode: UInt) = settings { setBatteryMode(mode) }
    fun beacon(enabled: Boolean) = settings { setBeacon(enabled) }
    fun startFindMy(applied: () -> Unit) = settings(applied) { startFindMy() }
    fun usbDisk(enabled: Boolean, applied: () -> Unit) = settings(applied) { setUsbDisk(enabled) }

    fun resetFindMy() {
        action(R.string.problems_setting_not_applied) {
            call { resetFindMy() }
            closeTransport()
        }
    }

    private fun settings(applied: () -> Unit = {}, operation: PlaudClient.() -> DeviceStatus) {
        action(R.string.problems_setting_not_applied) {
            updateStatus(call(operation))
            applied()
        }
    }

    fun firmware(completed: (String?) -> Unit) {
        action(R.string.problems_server) { completed(call { firmwareUpdate() }) }
    }

    fun startMonitoring() {
        val snapshot = state.value
        val target = client ?: return
        if (!snapshot.connected || snapshot.status?.phase != "recording" ||
            snapshot.working || snapshot.downloading || monitorJob?.isCompleted == false
        ) return
        val playback = LivePlayback(app)
        livePlayback = playback
        mutable.update { it.copy(listening = true, issue = null) }
        monitorJob = scope.launch {
            val player = launch {
                try {
                    playback.playBatches()
                } catch (error: Exception) {
                    if (error is CancellationException && error !is TimeoutCancellationException) throw error
                    mutable.update { it.copy(issue = R.string.play_failed) }
                    playback.stop()
                    withContext(Dispatchers.IO) { target.cancel() }
                }
            }
            try {
                withContext(Dispatchers.IO) { target.monitorLive(playback) }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                if (error !is PlaudException.Cancelled && state.value.connected) {
                    mutable.update { it.copy(issue = problem(error, R.string.problems_not_playable)) }
                }
            } finally {
                playback.finish()
                withContext(NonCancellable) { player.join() }
                livePlayback = null
                mutable.update { it.copy(listening = false) }
            }
        }
    }

    fun stopMonitoring(): Job? {
        livePlayback?.stop()
        return interrupt(monitorJob)
    }

    fun autoDownload(enabled: Boolean) {
        prefs.edit { putBoolean("auto-download", enabled) }
        autoPaused = false
        mutable.update { it.copy(policyAutoDownload = enabled) }
        if (enabled) maybeAutoDownload()
    }

    fun download(sessionId: UInt? = null) {
        autoPaused = false
        beginTransfer(sessionId)
    }

    fun cancelDownload() {
        autoPaused = true
        interruptTransfer()
        mutable.update { it.copy(transferIssue = R.string.download_paused) }
    }

    private fun interruptTransfer(): Job? = interrupt(transferJob)

    private fun interrupt(job: Job?): Job? {
        val active = job?.takeUnless { it.isCompleted } ?: return null
        val target = client ?: return null
        if (active.isActive) {
            active.cancel()
            scope.launch(Dispatchers.IO) {
                while (!active.isCompleted) {
                    target.cancel()
                    delay(50L)
                }
            }
        }
        return active
    }

    private fun maybeAutoDownload() {
        if (state.value.policyAutoDownload && !autoPaused) beginTransfer(null)
    }

    private fun beginTransfer(sessionId: UInt?) {
        val snapshot = state.value
        if (!snapshot.connected || !snapshot.idle || transferJob?.isCompleted == false) return
        if (snapshot.recordings.none { it.onDevice && (!it.downloaded || it.playbackPath == null) && !it.trashed && (sessionId == null || it.sessionId == sessionId) }) return
        mutable.update { it.copy(downloading = true, progress = null, transferIssue = null) }
        transferJob = scope.launch {
            val target = checkNotNull(client)
            val progressJob = launch {
                while (isActive) {
                    val progress = withContext(Dispatchers.IO) { target.progress() }
                    mutable.update { it.copy(progress = progress) }
                    delay(200L)
                }
            }
            try {
                call {
                    if (sessionId == null) autoSync() else download(sessionId)
                }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                if (!autoPaused && state.value.connected) {
                    mutable.update { it.copy(transferIssue = problem(error, R.string.problems_transfer_stopped)) }
                }
            } finally {
                withContext(NonCancellable) {
                    progressJob.cancelAndJoin()
                    refreshLibrary()
                    mutable.update { it.copy(downloading = false, progress = null) }
                }
            }
        }
    }

    fun renameRecording(id: UInt, value: String, completed: () -> Unit) =
        libraryAction(completed) { rename(id, value.trim()) }

    fun trash(id: UInt, completed: () -> Unit) = libraryAction(completed) { trash(id) }
    fun restore(id: UInt) = libraryAction { restore(id) }
    fun emptyTrash() = libraryAction { emptyTrash() }

    fun deleteFromDevice(ids: Collection<UInt>) = libraryAction {
        deleteVerifiedRecordings(ids.toList())
    }

    fun deleteWithoutCopy(id: UInt, expectedSize: UInt) = libraryAction { deleteWithoutCopy(id, expectedSize) }

    private fun libraryAction(completed: () -> Unit = {}, operation: PlaudClient.() -> Unit) {
        action(R.string.problems_file_failed) {
            try {
                call(operation)
                completed()
            } finally {
                refreshLibrary()
            }
        }
    }

    fun forgetDevice() {
        action(R.string.save_failed) {
            stopConnection()
            connectJob?.join()
            transferJob?.join()
            call {
                forgetDevice()
                saveSecrets(this)
            }
            mutable.update { it.copy(stage = Stage.CHOOSE, serial = null, nearby = emptyList(), recordings = emptyList()) }
            updateLibrary()
            if (visible) scan()
        }
    }

    fun signOut() = exit(false)
    fun leaveTest() = exit(true)

    private fun exit(simulated: Boolean) {
        action(R.string.save_failed) {
            stopConnection()
            stopScan()
            scanJob?.join()
            connectJob?.join()
            transferJob?.join()
            if (!simulated) {
                call {
                    secrets.clear()
                    signOut()
                }
            }
            testChoice = null
            app.stopService(Intent(app, AudioPlaybackService::class.java))
            replaceClient(withContext(Dispatchers.IO) { environment.client(Source.REAL) })
            mutable.update {
                SessionState(
                    stage = Stage.WELCOME,
                    policyAutoDownload = it.policyAutoDownload,
                    availability = it.availability,
                    working = it.working,
                )
            }
        }
    }

    fun resetUnreadableAccount() {
        action(R.string.save_failed) {
            withContext(Dispatchers.IO) { secrets.clear() }
            mutable.update { it.copy(stage = Stage.WELCOME) }
            replaceClient(withContext(Dispatchers.IO) { environment.client(Source.REAL) })
        }
    }

    private suspend fun replaceClient(next: PlaudClient) {
        withContext(Dispatchers.IO) {
            operations.withLock { client?.destroy() }
        }
        client = next
    }

    private suspend fun updateLibrary() {
        val connected = state.value.connected
        val (recordings, verified) = call {
            recordings() to if (connected && state.value.idle) deletable().toSet() else emptySet()
        }
        mutable.update {
            // The recorder sends no list while it is recording or out of reach. Keep its last known entries.
            val merged = if (connected && it.connected && it.idle) recordings else recordings.withDeviceEntries(it.recordings)
            it.copy(
                recordings = merged.sortedByDescending(Recording::sessionId),
                verified = if (it.connected) verified else emptySet(),
                listLoaded = true,
            )
        }
    }

    private suspend fun refreshLibrary() {
        try {
            updateLibrary()
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            mutable.update { it.copy(issue = problem(error, R.string.data_error), listLoaded = true) }
        }
    }

    private fun updateStatus(status: DeviceStatus) = mutable.update {
        it.copy(status = status, statusAt = SystemClock.elapsedRealtime())
    }

    private fun action(@StringRes fallback: Int, block: suspend () -> Unit) {
        if (commandJob?.isActive == true) return
        commandJob = scope.launch {
            mutable.update { it.copy(working = true, issue = null) }
            try {
                block()
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                mutable.update { it.copy(issue = problem(error, fallback)) }
            } finally {
                mutable.update { it.copy(working = false) }
            }
        }
    }

    private suspend fun <T> call(operation: PlaudClient.() -> T): T = withContext(Dispatchers.IO) {
        operations.withLock { checkNotNull(client).operation() }
    }

    private fun saveSecrets(client: PlaudClient) {
        val data = checkNotNull(client.exportSecrets()) { "The SDK did not export the signed-in account." }
        try {
            secrets.write(data)
        } finally {
            data.fill(0)
        }
    }

    private companion object {
        const val LOCAL_SERIAL = "8810000000000001"
        const val LOCAL_OPTIONS = """{"recordingSeconds":[3,8],"serial":"$LOCAL_SERIAL"}"""
        const val SCAN_MS = 15_000L
        const val BATTERY_MS = 60_000L
        const val POLL_DELAY_MS = 100L
        val RETRY_MS = longArrayOf(2_000, 2_000, 5_000, 10_000, 30_000)
    }
}

internal fun parseBridgeEndpoint(text: String): URI? {
    val uri = runCatching { URI(text.trim()) }.getOrNull() ?: return null
    return uri.takeIf {
        it.scheme == "ws" && it.host in setOf("127.0.0.1", "localhost", "10.0.2.2") &&
            it.port in 1..65_535 && it.path == "/gatt" && it.userInfo == null &&
            it.query == null && it.fragment == null
    }
}

private class AppProblem(@get:StringRes val resource: Int) : IOException()

@StringRes
private fun problem(error: Exception, @StringRes fallback: Int): Int {
    when (error) {
        is AppProblem -> return error.resource
        is PlaudException.PartialDeletion -> return R.string.partial_deletion
        is PlaudException.AccountRejected -> return R.string.problems_account_rejected
        is PlaudException.Cancelled -> return R.string.problems_transfer_stopped
        is PlaudException.Disconnected -> return R.string.problems_disconnected
        is PlaudException.SignedOut -> return R.string.problems_sign_in_expired
        is PlaudException.RegistrationRequired -> return R.string.register_text
    }
    if (error is BleUnavailableException) return when (error.availability) {
        BleAvailability.UNSUPPORTED -> R.string.problems_bluetooth_missing
        BleAvailability.PERMISSION_REQUIRED -> R.string.problems_bluetooth_denied
        BleAvailability.BLUETOOTH_OFF -> R.string.problems_bluetooth_off
        BleAvailability.LOCATION_OFF -> R.string.location_off
        BleAvailability.AVAILABLE -> fallback
    }
    if (error is SecurityException) return R.string.problems_bluetooth_denied
    val message = when (error) {
        is PlaudException.Account -> error.reason
        is PlaudException.Device -> error.reason
        is PlaudException.InvalidInput -> error.reason
        is PlaudException.Library -> error.reason
        else -> error.message.orEmpty()
    }.lowercase()
    return when {
        "password" in message && ("wrong" in message || "invalid" in message || "incorrect" in message) ->
            R.string.problems_wrong_password
        "another account" in message || "account rejected" in message || "authentication rejected" in message ->
            R.string.problems_account_rejected
        "expired" in message || "unauthorized" in message -> R.string.problems_sign_in_expired
        "register" in message && "already" in message -> R.string.problems_bound_elsewhere
        ("usb" in message && ("disk" in message || "drive" in message)) ||
            ("sent no" in message && "list" in message) -> R.string.problems_usb_disk
        "recorder is full" in message -> R.string.problems_storage_full
        "microphone" in message && "unavailable" in message -> R.string.problems_microphone_failed
        "charge the recorder" in message -> R.string.problems_battery_empty
        "firmware update to finish" in message -> R.string.problems_updating
        "not connected" in message || "connection closed" in message || "disconnected" in message ->
            R.string.problems_disconnected
        "no verified" in message || "verified copy" in message -> R.string.problems_no_copy
        "recording is active" in message || "recording is already active" in message ||
            "device is recording" in message || "while recording" in message -> R.string.problems_recording_active
        "network" in message || "dns" in message || "could not send the request" in message -> R.string.problems_offline
        else -> fallback
    }
}

/** Adds what an earlier list of the recorder said to a list that only covers saved copies. */
internal fun List<Recording>.withDeviceEntries(previous: List<Recording>): List<Recording> {
    val onDevice = previous.filter(Recording::onDevice).associateBy(Recording::sessionId)
    val saved = map { if (it.sessionId in onDevice) it.copy(onDevice = true) else it }
    val listed = saved.mapTo(mutableSetOf(), Recording::sessionId)
    return saved + onDevice.values.filter { it.sessionId !in listed && !it.downloaded }
}
