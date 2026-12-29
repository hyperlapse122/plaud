package dev.h82.plaud.example

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import dev.h82.plaud.BleAvailability

@Composable
internal fun DeviceScreen(state: SessionState, session: PlaudSession, recovery: BluetoothRecovery, rename: () -> Unit) {
    var notice by remember { mutableStateOf<Int?>(null) }
    val status = state.status
    val canSet = state.idle && !state.working && !state.downloading
    Page(R.string.device, actions = { RefreshAction(session, state) }) {
        state.issue?.let { ProblemText(it) }
        Section(R.string.connection) {
            ConnectionText(state)
            if (state.source == Source.REAL && state.availability != BleAvailability.AVAILABLE) {
                BluetoothRecoveryContent(state.availability, recovery)
            } else {
                when (state.link) {
                    LinkState.OFF -> PrimaryButton(R.string.connect, session::connect, enabled = !state.working)
                    LinkState.WAITING -> {
                        SecondaryButton(R.string.retry, session::connect, enabled = !state.working)
                        TextAction(R.string.disconnect, session::disconnect)
                    }
                    else -> SecondaryButton(R.string.disconnect, session::disconnect)
                }
            }
        }
        val unknown = stringResource(R.string.unknown)
        Fact(R.string.name, status?.name ?: unknown)
        if (status != null) TextAction(R.string.change_device_name, rename, enabled = canSet)
        val level = status?.battery?.let { stringResource(R.string.percent_value, it.toInt()) }
        Fact(
            R.string.battery,
            if (level != null && status.charging) {
                stringResource(R.string.battery_both, level, stringResource(R.string.charging))
            } else level ?: unknown,
        )
        val free = status?.freeBytes
        val total = status?.totalBytes
        Fact(
            R.string.free_space,
            if (free != null && total != null) stringResource(R.string.free_of, fileSize(free), fileSize(total)) else unknown,
        )
        Fact(R.string.firmware, status?.firmware?.let { stringResource(R.string.firmware_value, it.toLong()) } ?: unknown)
        Fact(R.string.serial_number, state.serial ?: unknown)
        if (status == null) {
            Note(R.string.device_offline)
        } else {
            if (!state.idle) Note(R.string.stop_recording_first)
            status.batteryMode?.let { BatteryMode(it, status.firmware, canSet, session::batteryMode) }
            status.findMy?.let { findMy ->
                Section(R.string.find_my) {
                    val label = when (findMy) {
                        0u -> R.string.find_my_states_off
                        1u -> R.string.find_my_states_pairing
                        else -> R.string.find_my_states_paired
                    }
                    Note(label)
                    when (findMy) {
                        0u -> TextAction(R.string.find_my_start, {
                            session.startFindMy { notice = R.string.find_my_cross_platform }
                        }, enabled = canSet)
                        else -> ConfirmAction(
                            R.string.find_my_reset, R.string.find_my_reset_title, R.string.find_my_reset_text,
                            session::resetFindMy, canSet, danger = true, confirm = R.string.remove,
                        )
                    }
                }
            }
            status.beacon?.let {
                ToggleRow(R.string.beacon, it, canSet, session::beacon)
                Note(R.string.beacon_note)
            }
            Section(R.string.usb_disk) {
                TextAction(R.string.usb_disk_on, {
                    session.usbDisk(true) { notice = R.string.usb_disk_on_done }
                }, enabled = canSet)
                TextAction(R.string.usb_disk_off, {
                    session.usbDisk(false) { notice = R.string.usb_disk_off_done }
                }, enabled = canSet)
                Note(R.string.usb_disk_note)
            }
        }
    }
    notice?.let { InfoDialog(stringResource(it)) { notice = null } }
}

@Composable
private fun BatteryMode(mode: UInt, firmware: UInt, enabled: Boolean, change: (UInt) -> Unit) {
    val choices = listOf(R.string.battery_modes_normal, R.string.battery_modes_low_power, R.string.battery_modes_automatic)
    var showing by rememberSaveable { mutableStateOf(false) }
    Section(R.string.battery_mode) {
        Box {
            TextAction(choices.getOrElse(mode.toInt()) { R.string.unknown }, { showing = true }, enabled)
            DropdownMenu(expanded = showing, onDismissRequest = { showing = false }) {
                choices.take(if (firmware >= 66304u) 3 else 2).forEachIndexed { index, item ->
                    DropdownMenuItem(
                        text = { Text(stringResource(item)) },
                        onClick = {
                            showing = false
                            if (mode != index.toUInt()) change(index.toUInt())
                        },
                    )
                }
            }
        }
        Note(R.string.battery_mode_note)
    }
}

@Composable
internal fun SettingsScreen(state: SessionState, session: PlaudSession, openTrash: () -> Unit) {
    var notice by remember { mutableStateOf<String?>(null) }
    var cleanup by remember { mutableStateOf<List<dev.h82.plaud.Recording>?>(null) }
    var availableFirmware by remember { mutableStateOf<String?>(null) }
    val emptyCleanup = stringResource(R.string.free_up_nothing)
    val firmwareCurrent = stringResource(R.string.firmware_current)
    val simulatedFirmware = stringResource(R.string.firmware_simulated)
    val deletable = state.recordings.filter { it.sessionId in state.verified }
    val trashCount = state.recordings.count { it.trashed }
    val canMaintain = state.connected && state.idle && !state.downloading && !state.working
    Page(R.string.settings) {
        state.issue?.let { ProblemText(it) }
        ToggleRow(R.string.auto_download, state.policyAutoDownload, action = session::autoDownload)
        Note(R.string.auto_download_note)
        Section(R.string.storage) {
            ActionRow(stringResource(R.string.trash), trashCount.toString(), openTrash)
            TextAction(R.string.free_up, {
                if (deletable.isEmpty()) notice = emptyCleanup else cleanup = deletable
            }, enabled = canMaintain)
            Note(R.string.free_up_note)
            if (!state.connected) Note(R.string.problems_disconnected)
            else if (!state.idle) Note(R.string.stop_recording_first)
        }
        Section(R.string.firmware) {
            TextAction(R.string.check_firmware, {
                if (state.source == Source.REAL) {
                    session.firmware { version ->
                        if (version == null) notice = firmwareCurrent else availableFirmware = version
                    }
                } else {
                    notice = simulatedFirmware
                }
            }, enabled = canMaintain)
            Note(if (state.source == Source.REAL) R.string.firmware_note else R.string.firmware_simulated)
        }
        if (state.source == Source.REAL) {
            Section(R.string.account) {
                ConfirmAction(
                    R.string.forget_device, R.string.forget_device_title, R.string.forget_device_text,
                    session::forgetDevice, enabled = !state.working,
                )
                ConfirmAction(
                    R.string.sign_out, R.string.sign_out_title, R.string.sign_out_text,
                    session::signOut, enabled = !state.working, danger = true,
                )
            }
        } else {
            Section(if (state.source == Source.LOCAL) R.string.simulated else R.string.external_simulated) {
                Note(R.string.simulated_note)
                TextAction(R.string.leave_simulator, session::leaveTest, enabled = !state.working)
            }
        }
    }
    cleanup?.let { confirmed ->
        val ids = confirmed.map { it.sessionId }
        val bytes = confirmed.sumOf { it.size.toLong() }.toULong()
        Confirmation(
            pluralStringResource(R.plurals.free_up_title, ids.size, ids.size),
            stringResource(R.string.free_up_text, fileSize(bytes)), R.string.delete,
            danger = true, onDismiss = { cleanup = null },
        ) {
            cleanup = null
            if (canMaintain && state.verified.containsAll(ids)) session.deleteFromDevice(ids)
            else notice = emptyCleanup
        }
    }
    notice?.let { InfoDialog(it) { notice = null } }
    availableFirmware?.let { version ->
        InfoDialog(stringResource(R.string.firmware_available, version), stringResource(R.string.firmware_note)) {
            availableFirmware = null
        }
    }
}

@Composable
internal fun RenameScreen(id: UInt?, state: SessionState, session: PlaudSession, back: () -> Unit) {
    val item = state.recordings.find { it.sessionId == id && !it.trashed }
    val initial = if (id == null) state.status?.name else item?.title
    var value by rememberSaveable(id) { mutableStateOf(initial.orEmpty()) }
    val known = initial != null
    Page(R.string.rename, back) {
        if (known) {
            OutlinedTextField(
                value,
                { value = it },
                Modifier.fillMaxWidth(),
                enabled = !state.working,
                label = { Text(stringResource(if (id == null) R.string.new_device_name else R.string.new_title)) },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                singleLine = true,
            )
            state.issue?.let { ProblemText(it) }
            PrimaryButton(R.string.save, enabled = value.isNotBlank() && value.trim() != initial && !state.working, onClick = {
                if (id == null) session.renameDevice(value, back) else session.renameRecording(id, value, back)
            })
        } else {
            Note(if (id == null) R.string.problems_disconnected else R.string.gone_title)
        }
        TextAction(R.string.cancel, back)
    }
}
