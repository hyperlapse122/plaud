package dev.h82.plaud.example

import android.content.Intent
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import dev.h82.plaud.BleAvailability
import dev.h82.plaud.NearbyNotePro

internal class BluetoothRecovery(
    val request: () -> Unit,
    val appSettings: () -> Unit,
    val bluetoothSettings: () -> Unit,
    val locationSettings: () -> Unit,
)

@Composable
internal fun rememberBluetoothRecovery(session: PlaudSession): BluetoothRecovery {
    val context = LocalContext.current
    val permissions = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        if (session.readAvailability() == BleAvailability.AVAILABLE) {
            if (session.state.value.stage == Stage.CHOOSE) session.scan()
            else session.connect()
        }
    }
    return BluetoothRecovery(
        request = { permissions.launch(session.bluetooth.requiredPermissions.toTypedArray()) },
        appSettings = {
            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri()))
        },
        bluetoothSettings = { context.startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)) },
        locationSettings = { context.startActivity(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)) },
    )
}

@Composable
internal fun BluetoothRecoveryContent(availability: BleAvailability, recovery: BluetoothRecovery) {
    when (availability) {
        BleAvailability.AVAILABLE -> Unit
        BleAvailability.UNSUPPORTED -> ProblemText(R.string.problems_bluetooth_missing)
        BleAvailability.PERMISSION_REQUIRED -> {
            ProblemText(R.string.problems_bluetooth_denied)
            PrimaryButton(R.string.allow_bluetooth, recovery.request)
            TextAction(R.string.open_app_settings, recovery.appSettings)
        }
        BleAvailability.BLUETOOTH_OFF -> {
            ProblemText(R.string.problems_bluetooth_off)
            PrimaryButton(R.string.open_bluetooth_settings, recovery.bluetoothSettings)
        }
        BleAvailability.LOCATION_OFF -> {
            ProblemText(R.string.location_off)
            PrimaryButton(R.string.open_location_settings, recovery.locationSettings)
        }
    }
}

@Composable
internal fun WelcomeScreen(state: SessionState, session: PlaudSession, signIn: () -> Unit) {
    var bridge by rememberSaveable { mutableStateOf(false) }
    val connecting = state.link == LinkState.CONNECTING
    Page(R.string.app_name) {
        Text(
            stringResource(R.string.welcome_title),
            Modifier.semantics { heading() },
            style = MaterialTheme.typography.displaySmall,
        )
        Note(R.string.welcome_text)
        if (!bridge) state.issue?.let { ProblemText(it) }
        PrimaryButton(R.string.sign_in, signIn, enabled = !state.working && !connecting)
        SecondaryButton(R.string.try_simulator, session::useLocal, enabled = !state.working && !connecting)
        TextAction(R.string.external_bridge, {
            session.clearIssue()
            bridge = true
        }, enabled = !state.working && !connecting)
        if (connecting && !bridge) Busy(R.string.preparing)
    }
    if (bridge) {
        BridgeDialog(state, session, connecting || state.working) {
            session.clearIssue()
            bridge = false
        }
    }
}

@Composable
private fun BridgeDialog(state: SessionState, session: PlaudSession, connecting: Boolean, close: () -> Unit) {
    var url by rememberSaveable { mutableStateOf("ws://10.0.2.2:") }
    var token by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = { if (!connecting) close() },
        title = { Text(stringResource(R.string.external_bridge)) },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                OutlinedTextField(
                    url, { url = it }, label = { Text(stringResource(R.string.bridge_url)) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    enabled = !connecting, singleLine = true,
                )
                OutlinedTextField(
                    token, { token = it }, label = { Text(stringResource(R.string.bridge_token)) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    visualTransformation = PasswordVisualTransformation(), enabled = !connecting, singleLine = true,
                )
                state.issue?.let { ProblemText(it) }
                if (connecting) Busy(R.string.link_connecting)
            }
        },
        dismissButton = { TextAction(R.string.cancel, close, enabled = !connecting) },
        confirmButton = {
            TextAction(R.string.connect, { session.useBridge(url, token.trim()) }, enabled = !connecting && token.isNotBlank())
        },
    )
}

@Composable
internal fun SignInScreen(state: SessionState, session: PlaudSession, back: () -> Unit) {
    var email by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    Page(R.string.sign_in, back) {
        Note(R.string.sign_in_note)
        OutlinedTextField(
            email, { email = it }, Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.email)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
            enabled = !state.working, singleLine = true,
        )
        PasswordField(R.string.password, R.string.show_password, R.string.hide_password, password, { password = it }, !state.working)
        PasswordField(R.string.response_key, R.string.show_response_key, R.string.hide_response_key, key, { key = it }, !state.working)
        state.issue?.let { ProblemText(it) }
        PrimaryButton(
            if (state.working) R.string.signing_in else R.string.sign_in,
            onClick = { session.signIn(email, password, key) },
            enabled = !state.working && email.isNotBlank() && password.isNotBlank(),
        )
        Note(R.string.sign_in_password_note)
    }
}

@Composable
private fun PasswordField(
    label: Int,
    show: Int,
    hide: Int,
    value: String,
    change: (String) -> Unit,
    enabled: Boolean,
) {
    var revealed by remember { mutableStateOf(false) }
    OutlinedTextField(
        value, change, Modifier.fillMaxWidth(),
        label = { Text(stringResource(label)) },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
        visualTransformation = if (revealed) VisualTransformation.None else PasswordVisualTransformation(),
        enabled = enabled, singleLine = true,
    )
    TextAction(if (revealed) hide else show, { revealed = !revealed }, enabled)
}

@Composable
internal fun ChooseDevice(state: SessionState, session: PlaudSession, recovery: BluetoothRecovery) {
    var registration by remember { mutableStateOf<NearbyNotePro?>(null) }
    val connecting = state.link == LinkState.CONNECTING
    LaunchedEffect(Unit) { session.scan() }
    Page(
        R.string.choose_device,
        actions = {
            ConfirmAction(R.string.sign_out, R.string.sign_out_title, R.string.sign_out_text, session::signOut, !state.working, danger = true)
        },
    ) {
        Note(R.string.search_hint)
        state.issue?.let { ProblemText(it) }
        BluetoothRecoveryContent(state.availability, recovery)
        if (state.availability == BleAvailability.AVAILABLE && !state.scanning && !connecting) {
            if (state.nearby.isEmpty()) Note(R.string.no_nearby)
            SecondaryButton(R.string.search_again, session::scan)
        }
        if (state.scanning || connecting) Busy(if (connecting) R.string.preparing else R.string.searching)
        state.nearby.forEach { device ->
            val advertisement = device.advertisement
            val name = stringResource(R.string.nearby_name, advertisement.serial.takeLast(4))
            val unregistered = advertisement.bound == false
            OutlinedButton(
                onClick = {
                    if (unregistered) registration = device else session.choose(device, false)
                },
                modifier = Modifier.fillMaxWidth(),
                enabled = !connecting && !state.working,
            ) {
                Text(
                    if (unregistered) stringResource(R.string.nearby_unregistered, name, stringResource(R.string.unregistered))
                    else name,
                )
            }
        }
    }
    registration?.let { device ->
        Confirmation(
            stringResource(R.string.register_title), stringResource(R.string.register_text), R.string.register,
            danger = false, onDismiss = { registration = null },
        ) {
            registration = null
            session.choose(device, true)
        }
    }
}
