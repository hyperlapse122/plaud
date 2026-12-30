package dev.h82.plaud.example

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

@Composable
internal fun Graphic(@DrawableRes id: Int, label: String? = null) {
    Icon(painterResource(id), contentDescription = label)
}

@Composable
internal fun Page(
    @StringRes title: Int,
    back: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Header(title, back, actions)
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = 720.dp).fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
                content = content,
            )
        }
    }
}

@Composable
internal fun Header(
    @StringRes title: Int,
    back: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    Surface {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 12.dp, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (back != null) IconButton(onClick = back) {
                Graphic(R.drawable.ic_back, stringResource(R.string.back))
            }
            Text(
                stringResource(title),
                Modifier.weight(1f).padding(start = if (back == null) 8.dp else 0.dp).semantics { heading() },
                style = MaterialTheme.typography.headlineSmall,
            )
            actions()
        }
    }
}

@Composable
internal fun Note(@StringRes label: Int, modifier: Modifier = Modifier) = Note(stringResource(label), modifier)

@Composable
internal fun Note(text: String, modifier: Modifier = Modifier) {
    Text(
        text, modifier,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
internal fun Section(@StringRes title: Int, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(top = 8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            stringResource(title),
            Modifier.semantics { heading() },
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
        )
        content()
    }
}

@Composable
internal fun ProblemText(@StringRes problem: Int) {
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        Text(
            stringResource(problem),
            Modifier.padding(14.dp),
            color = MaterialTheme.colorScheme.onErrorContainer,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
internal fun Busy(@StringRes message: Int) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        CircularProgressIndicator(Modifier.widthIn(max = 24.dp).heightIn(max = 24.dp), strokeWidth = 2.dp)
        Note(message)
    }
}

@Composable
internal fun PrimaryButton(
    @StringRes label: Int,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    danger: Boolean = false,
) {
    Button(
        onClick,
        modifier.fillMaxWidth().heightIn(min = 48.dp),
        enabled = enabled,
        colors = if (danger) ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error)
        else ButtonDefaults.buttonColors(),
    ) { Text(stringResource(label)) }
}

@Composable
internal fun SecondaryButton(
    @StringRes label: Int,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    OutlinedButton(onClick, modifier.fillMaxWidth().heightIn(min = 48.dp), enabled = enabled) {
        Text(stringResource(label))
    }
}

@Composable
internal fun TextAction(@StringRes label: Int, onClick: () -> Unit, enabled: Boolean = true) {
    TextButton(onClick = onClick, enabled = enabled, modifier = Modifier.heightIn(min = 48.dp)) {
        Text(stringResource(label))
    }
}

@Composable
internal fun Fact(@StringRes name: Int, value: String) {
    ListItem(
        headlineContent = { Text(stringResource(name)) },
        supportingContent = { Note(value) },
    )
}

@Composable
internal fun ToggleRow(@StringRes label: Int, checked: Boolean, enabled: Boolean = true, action: (Boolean) -> Unit) {
    ListItem(
        headlineContent = { Text(stringResource(label)) },
        trailingContent = { Switch(checked, onCheckedChange = null, enabled = enabled) },
        modifier = Modifier.fillMaxWidth().toggleable(
            value = checked, enabled = enabled, role = Role.Switch, onValueChange = action,
        ),
    )
}

@Composable
internal fun ConfirmAction(
    @StringRes label: Int,
    @StringRes title: Int,
    @StringRes body: Int,
    onConfirm: () -> Unit,
    enabled: Boolean = true,
    danger: Boolean = false,
    @StringRes confirm: Int = label,
) {
    var showing by rememberSaveable { mutableStateOf(false) }
    TextAction(label, { showing = true }, enabled)
    if (showing) Confirmation(
        stringResource(title), stringResource(body), confirm, danger, { showing = false },
    ) {
        showing = false
        if (enabled) onConfirm()
    }
}

@Composable
internal fun Confirmation(
    title: String,
    body: String,
    @StringRes confirm: Int,
    danger: Boolean,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(body, Modifier.verticalScroll(rememberScrollState())) },
        dismissButton = { TextAction(R.string.cancel, onDismiss) },
        confirmButton = {
            TextButton(
                onClick = onConfirm,
                colors = if (danger) ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error)
                else ButtonDefaults.textButtonColors(),
            ) { Text(stringResource(confirm)) }
        },
    )
}

@Composable
internal fun InfoDialog(title: String, body: String? = null, close: () -> Unit) {
    AlertDialog(
        onDismissRequest = close,
        title = { Text(title) },
        text = if (body != null) ({ Text(body) }) else null,
        confirmButton = { TextAction(R.string.ok, close) },
    )
}
