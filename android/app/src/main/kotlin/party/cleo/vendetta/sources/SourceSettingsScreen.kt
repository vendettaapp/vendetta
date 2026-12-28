package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SourceSetting
import party.cleo.vendetta.core.SourceSettingKind
import party.cleo.vendetta.core.SourceSettingOption
import party.cleo.vendetta.core.SourceSettingValue
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** A source's own settings, as its extension describes them. */
// parity: sources.settings
@Composable
fun SourceSettingsScreen(source: ReadingSource) {
    val app = app
    var settings by kept("settings") { mutableStateOf<List<SourceSetting>?>(null) }
    var problem by remember { mutableStateOf<CoreException?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val load: suspend () -> Unit = {
        problem = null
        problem = failure { settings = app.runInBackground { sourceSettings(source.backend, source.id) } }
    }
    val change = { setting: SourceSetting, value: SourceSettingValue ->
        app.scope.launch {
            error = failure { settings = app.runInBackground { changeSourceSetting(source.backend, source.id, setting.position, value) } }
            if (error != null) load()
        }
        Unit
    }
    LaunchedEffect(Unit) { load() }
    Screen(source.name) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            val all = settings
            val failed = problem
            if (all != null) group { all.forEach { setting -> row { SourceSettingRow(setting) { change(setting, it) } } } }
            else if (failed != null) item { ErrorView(failed, compact = true, retry = load) }
            else item { Spinner() }
        }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun SourceSettingRow(setting: SourceSetting, change: (SourceSettingValue) -> Unit) {
    val perform = LocalActionHandler.current
    when (val kind = setting.kind) {
        is SourceSettingKind.Toggle -> SwitchRow(setting.title, kind.isOn, setting.isEnabled, setting.summary) { change(SourceSettingValue.Toggle(it)) }
        is SourceSettingKind.Text -> {
            var isEditing by remember { mutableStateOf(false) }
            TextSettingRow(setting, kind.value) { isEditing = true }
            if (isEditing) TextPromptDialog(setting.title, kind.hint, T.common.save, initial = kind.value, allowsEmpty = true, keyboard = KeyboardOptions(autoCorrectEnabled = false), onClosed = { isEditing = false }) {
                change(SourceSettingValue.Text(it))
            }
        }
        is SourceSettingKind.Choice -> TextSettingRow(setting, kind.options.firstOrNull { it.value == kind.value }?.title.orEmpty()) {
            perform.open(Place.Own { SingleChoiceScreen(setting.title, kind.options, kind.value) { change(SourceSettingValue.Text(it)) } })
        }
        is SourceSettingKind.MultiChoice -> TextSettingRow(setting, if (kind.values.isEmpty()) T.sources.none else "${kind.values.size}") {
            perform.open(Place.Own { MultiChoiceScreen(setting.title, kind.options, kind.values) { change(SourceSettingValue.MultiChoice(it)) } })
        }
    }
}

@Composable
private fun TextSettingRow(setting: SourceSetting, value: String, onClick: () -> Unit) = FormRowLayout(enabled = setting.isEnabled, onClick = onClick) {
    RowTitles(setting.title, setting.summary, Modifier.weight(1f))
    Text(value, Modifier.widthIn(max = 140.dp), color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
}

@Composable
private fun SingleChoiceScreen(title: String, options: List<SourceSettingOption>, value: String?, change: (String) -> Unit) {
    val back = LocalBack.current
    Screen(title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                options.forEach { option ->
                    row {
                        FormRowLayout(onClick = {
                            change(option.value)
                            back()
                        }) {
                            Text(option.title, Modifier.weight(1f))
                            if (option.value == value) Symbol(R.drawable.ic_check, T.android.selected, tint = palette.link)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MultiChoiceScreen(title: String, options: List<SourceSettingOption>, values: List<String>, change: (List<String>) -> Unit) {
    var chosen by remember { mutableStateOf(values) }
    Screen(title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                options.forEach { option ->
                    row {
                        SwitchRow(option.title, option.value in chosen) { on ->
                            chosen = options.map { it.value }.filter { if (it == option.value) on else it in chosen }
                            change(chosen)
                        }
                    }
                }
            }
        }
    }
}
