package dev.h82.plaud.example

import android.os.SystemClock
import android.text.format.Formatter
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.Progress
import dev.h82.plaud.Recording
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
internal fun RecordingsScreen(
    state: SessionState,
    session: PlaudSession,
    recovery: BluetoothRecovery,
    openDevice: () -> Unit,
    openRecording: (UInt) -> Unit,
) {
    val locale = LocalConfiguration.current.locales[0]
    val groups = remember(state.recordings) {
        state.recordings.filterNot { it.trashed }.groupBy { recordingDate(it.sessionId).toLocalDate() }
    }
    Column(Modifier.fillMaxSize()) {
        Header(R.string.recordings, actions = { RefreshAction(session, state) })
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 720.dp).fillMaxWidth(),
                contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                item("recorder") { RecorderCard(state, session, recovery) }
                state.issue?.let { item("issue") { ProblemText(it) } }
                if (state.downloading || state.transferIssue != null) {
                    item("download-status") { TransferStatus(state, session) }
                } else if (groups.values.flatten().any { it.onDevice && !it.downloaded } && state.connected && state.idle) {
                    item("download-all") {
                        SecondaryButton(R.string.download_all, onClick = { session.download() }, enabled = !state.working)
                    }
                }
                if (groups.isEmpty()) {
                    item("empty") {
                        if (!state.listLoaded) Busy(R.string.app_initializing)
                        else Column(Modifier.padding(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            val noList = state.connected && state.issue == R.string.problems_usb_disk
                            Text(stringResource(if (noList) R.string.no_list else R.string.no_recordings), style = MaterialTheme.typography.titleMedium)
                            Note(if (state.connected) R.string.no_recordings_hint else R.string.no_recordings_offline)
                            if (!state.connected && state.availability != BleAvailability.AVAILABLE && state.source == Source.REAL) {
                                TextAction(R.string.open_device, openDevice)
                            }
                        }
                    }
                }
                groups.forEach { (date, recordings) ->
                    item("date-$date") {
                        Text(
                            date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale)),
                            Modifier.padding(top = 14.dp).semantics { heading() },
                            style = MaterialTheme.typography.titleSmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                    items(recordings, key = { it.sessionId.toLong() }) { recording ->
                        val metadata = recordingLength(recording)
                        val subtitle = when {
                            state.progress?.sessionId == recording.sessionId -> progressLabel(state.progress)
                            recording.partialBytes > 0u && !recording.downloaded ->
                                stringResource(R.string.partially_downloaded, fileSize(recording.partialBytes.toULong()))
                            recording.downloaded -> metadata
                            state.downloading && recording.onDevice -> stringResource(R.string.waiting_to_download)
                            else -> stringResource(R.string.on_device_only)
                        }
                        val time = recordingDate(recording.sessionId).format(
                            DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale),
                        )
                        ActionRow(recording.title.ifBlank { time }, subtitle) { openRecording(recording.sessionId) }
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    }
                }
            }
        }
    }
}

@Composable
internal fun ConnectionText(state: SessionState) {
    val connection = stringResource(state.link.label)
    val battery = state.status?.battery?.let { stringResource(R.string.percent_value, it.toInt()) }
    val detail = if (battery != null) stringResource(R.string.connected_battery, connection, battery) else connection
    Note(detail, Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}

@Composable
private fun RecorderCard(state: SessionState, session: PlaudSession, recovery: BluetoothRecovery) {
    val status = state.status
    val phase = status?.phase
    val armed = state.connected && !state.working
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(status?.name ?: stringResource(R.string.note_pro), style = MaterialTheme.typography.titleLarge)
            val source = when (state.source) {
                Source.LOCAL -> R.string.simulated
                Source.REMOTE -> R.string.external_simulated
                Source.REAL -> null
            }
            source?.let { Note(it) }
            ConnectionText(state)
            if (state.source == Source.REAL && state.availability != BleAvailability.AVAILABLE) {
                BluetoothRecoveryContent(state.availability, recovery)
            } else {
                when (state.link) {
                    LinkState.OFF -> PrimaryButton(R.string.connect, session::connect, enabled = !state.working)
                    LinkState.WAITING -> PrimaryButton(R.string.retry, session::connect, enabled = !state.working)
                    LinkState.SEARCHING, LinkState.CONNECTING -> Unit
                    LinkState.CONNECTED -> when (phase) {
                        "idle" -> PrimaryButton(R.string.record, session::startRecord, enabled = armed, danger = true)
                        "recording", "paused" -> {
                            RecordedTime(state)
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                SecondaryButton(
                                    if (phase == "paused") R.string.resume else R.string.pause,
                                    if (phase == "paused") session::resumeRecord else session::pauseRecord,
                                    Modifier.weight(1f), armed,
                                )
                                PrimaryButton(R.string.stop, session::stopRecord, Modifier.weight(1f), armed, danger = true)
                            }
                            if (phase == "recording") {
                                TextAction(
                                    if (state.listening) R.string.stop_listening else R.string.monitor,
                                    {
                                        if (state.listening) session.stopMonitoring()
                                        else session.startMonitoring()
                                    },
                                    enabled = armed,
                                )
                                Note(R.string.monitor_note)
                            }
                        }
                    }
                }
            }
            if (state.source == Source.LOCAL && state.connected) {
                TextAction(R.string.demo_press_record, session::pressTestButton, enabled = !state.working)
            }
        }
    }
}

@Composable
private fun RecordedTime(state: SessionState) {
    val status = state.status ?: return
    var now by remember(state.statusAt) { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(state.statusAt, status.phase) {
        while (status.phase == "recording") {
            now = SystemClock.elapsedRealtime()
            delay(250L)
        }
    }
    val ms = status.recordedMs.toLong() + if (status.phase == "recording") (now - state.statusAt).coerceAtLeast(0) else 0
    Text(
        clock(ms / 1000),
        style = MaterialTheme.typography.displaySmall.copy(fontFeatureSettings = "tnum"),
    )
    Note(
        if (status.phase == "paused") R.string.paused else R.string.recording,
        Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
}

@Composable
internal fun RecordingScreen(
    id: UInt?,
    state: SessionState,
    session: PlaudSession,
    back: () -> Unit,
    onRename: (UInt) -> Unit,
    onShare: suspend (File, String) -> Unit,
) {
    val recording = state.recordings.find { it.sessionId == id && !it.trashed }
    val locale = LocalConfiguration.current.locales[0]
    val shareScope = rememberCoroutineScope()
    var deleting by remember(id) { mutableStateOf<Deletion?>(null) }
    var shareFailed by remember(id) { mutableStateOf(false) }
    val enabled = state.connected && state.idle && !state.working && !state.downloading
    val playback = rememberAudioControl()
    Page(R.string.recording_title, back) {
        if (recording == null) {
            Note(if (state.listLoaded) R.string.gone_title else R.string.app_initializing)
            return@Page
        }
        val date = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM).withLocale(locale)
            .format(recordingDate(recording.sessionId))
        val title = recording.title.ifBlank { date }
        val audio = recording.playbackPath?.let(::File)
        Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
        state.issue?.let { ProblemText(it) }
        if (shareFailed) ProblemText(R.string.problems_file_failed)
        playback.problemFor(audio)?.let { ProblemText(it) }
        when {
            audio != null -> RecordingPlayer(audio, title, recording.seconds, playback)
            recording.downloaded -> ProblemText(R.string.problems_not_playable)
            else -> Note(R.string.not_downloaded)
        }
        if (state.downloading || state.transferIssue != null) TransferStatus(state, session)
        if (recording.onDevice && audio == null && !state.downloading) {
            PrimaryButton(
                if (recording.partialBytes > 0u) R.string.resume_download else R.string.download_one,
                onClick = { session.download(recording.sessionId) },
                enabled = enabled,
            )
            if (!state.connected) Note(R.string.problems_disconnected)
            else if (!state.idle) Note(R.string.stop_recording_first)
        }
        Section(R.string.details_heading) {
            Fact(R.string.recorded, date)
            Fact(R.string.length, recordingLength(recording))
            Fact(R.string.size, fileSize(recording.size.toULong()))
            Fact(
                R.string.copies,
                stringResource(
                    when {
                        !recording.downloaded -> R.string.copy_device
                        recording.onDevice -> R.string.copy_both
                        else -> R.string.copy_phone
                    },
                ),
            )
        }
        Section(R.string.recording_actions) {
            if (recording.downloaded) {
                TextAction(R.string.rename, { onRename(recording.sessionId) }, enabled = !state.working)
                if (audio != null) TextAction(R.string.share, {
                    shareScope.launch { shareFailed = runCatching { onShare(audio, title) }.isFailure }
                }, enabled = !state.working)
                TextAction(R.string.move_to_trash, {
                    playback.stop(audio)
                    session.trash(recording.sessionId, back)
                }, enabled = !state.working)
            }
            if (recording.onDevice) TextAction(R.string.delete_from_device, { deleting = Deletion(recording, recording.sessionId in state.verified) }, enabled)
        }
    }
    deleting?.let { request ->
        val selected = request.recording
        val checked = request.verified
        val severity = when {
            checked -> R.string.delete_with_copy
            selected.downloaded -> R.string.delete_unplayable
            else -> R.string.delete_without_copy
        }
        Confirmation(
            stringResource(R.string.delete_from_device_title),
            stringResource(severity),
            if (checked) R.string.delete else R.string.delete_only_copy,
            danger = true,
            onDismiss = { deleting = null },
        ) {
            deleting = null
            if (enabled && recording?.sessionId == selected.sessionId && recording.size == selected.size && recording.onDevice) {
                if (checked || selected.sessionId in state.verified) session.deleteFromDevice(listOf(selected.sessionId))
                else session.deleteWithoutCopy(selected.sessionId, selected.size)
            }
        }
    }
}

private data class Deletion(val recording: Recording, val verified: Boolean)

@Composable
internal fun TrashScreen(state: SessionState, session: PlaudSession, back: () -> Unit) {
    val deleted = state.recordings.filter { it.trashed }
    var empty by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        Header(R.string.trash, back, actions = {
            if (deleted.isNotEmpty()) TextAction(R.string.empty_trash, { empty = true }, enabled = !state.working)
        })
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 720.dp).fillMaxWidth(),
                contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                state.issue?.let { item("issue") { ProblemText(it) } }
                item("trash-note") { Note(if (deleted.isEmpty()) R.string.trash_empty else R.string.trash_note) }
                items(deleted, key = { it.sessionId.toLong() }) { recording ->
                    ListItem(
                        headlineContent = { Text(recording.title.ifBlank { recordingDate(recording.sessionId).toLocalDate().toString() }) },
                        supportingContent = { Note(fileSize(recording.size.toULong())) },
                        trailingContent = {
                            TextAction(R.string.restore, { session.restore(recording.sessionId) }, enabled = !state.working)
                        },
                    )
                }
            }
        }
    }
    if (empty && deleted.isNotEmpty()) Confirmation(
        pluralStringResource(R.plurals.empty_trash_title, deleted.size, deleted.size),
        stringResource(R.string.empty_trash_text), R.string.delete, danger = true,
        onDismiss = { empty = false },
    ) {
        empty = false
        if (!state.working) session.emptyTrash()
    }
}

@Composable
internal fun RefreshAction(session: PlaudSession, state: SessionState) {
    IconButton(onClick = session::refresh, enabled = !state.working && !state.downloading) {
        Graphic(R.drawable.ic_refresh, stringResource(R.string.refresh))
    }
}

@Composable
internal fun ActionRow(title: String, subtitle: String, action: () -> Unit) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = { Note(subtitle) },
        trailingContent = { Graphic(R.drawable.ic_next) },
        modifier = Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = action),
    )
}

@Composable
private fun TransferStatus(state: SessionState, session: PlaudSession) {
    Column(
        Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        val progress = state.progress
        if (state.downloading) {
            Note(progress?.let { progressLabel(it) } ?: stringResource(R.string.waiting_to_download))
            if (progress != null && progress.total > 0u) {
                LinearProgressIndicator(
                    progress = { (progress.received.toDouble() / progress.total.toDouble()).toFloat().coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                )
            } else {
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            TextAction(R.string.stop_download, session::cancelDownload)
        }
        state.transferIssue?.let { Note(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    }
}

@Composable
private fun progressLabel(progress: Progress): String {
    val percent = if (progress.total == 0u) 0 else (100L * progress.received.toLong() / progress.total.toLong()).toInt()
    return stringResource(R.string.downloading, percent.coerceIn(0, 100))
}

@Composable
private fun recordingLength(recording: Recording): String =
    if (recording.downloaded) clock(recording.seconds.toLong())
    else stringResource(R.string.about, clock(recording.seconds.toLong().takeIf { it > 0 } ?: recording.size.toLong() / 4268))

@Composable
internal fun fileSize(bytes: ULong): String = Formatter.formatShortFileSize(LocalContext.current, bytes.toLong())

private fun recordingDate(id: UInt): ZonedDateTime =
    Instant.ofEpochSecond(id.toLong()).atZone(ZoneId.systemDefault())

internal fun clock(seconds: Long): String {
    val whole = seconds.coerceAtLeast(0)
    return if (whole < 3600) "%02d:%02d".format(Locale.ROOT, whole / 60, whole % 60)
    else "%d:%02d:%02d".format(Locale.ROOT, whole / 3600, whole / 60 % 60, whole % 60)
}
