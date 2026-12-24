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
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SettingKind
import party.cleo.vendetta.core.SettingOption
import party.cleo.vendetta.core.SettingValue
import party.cleo.vendetta.core.SourceSetting
import party.cleo.vendetta.design.AskText
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Titles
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
        problem = failure { settings = app.ask { sourceSettings(source.place, source.id) } }
    }
    val change = { setting: SourceSetting, value: SettingValue ->
        app.scope.launch {
            error = failure { settings = app.ask { changeSourceSetting(source.place, source.id, setting.position, value) } }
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
private fun SourceSettingRow(setting: SourceSetting, change: (SettingValue) -> Unit) {
    val perform = LocalPerform.current
    when (val kind = setting.kind) {
        is SettingKind.Toggle -> SwitchRow(setting.title, kind.on, setting.enabled, setting.summary) { change(SettingValue.Toggle(it)) }
        is SettingKind.Text -> {
            var isEditing by remember { mutableStateOf(false) }
            ValueLine(setting, kind.value) { isEditing = true }
            if (isEditing) AskText(setting.title, kind.hint, T.common.save, initial = kind.value, allowsEmpty = true, keyboard = KeyboardOptions(autoCorrectEnabled = false), onClosed = { isEditing = false }) {
                change(SettingValue.Text(it))
            }
        }
        is SettingKind.Choice -> ValueLine(setting, kind.options.firstOrNull { it.value == kind.value }?.title.orEmpty()) {
            perform.open(Place.Own { OneChoiceScreen(setting.title, kind.options, kind.value) { change(SettingValue.Text(it)) } })
        }
        is SettingKind.Choices -> ValueLine(setting, if (kind.values.isEmpty()) T.sources.none else "${kind.values.size}") {
            perform.open(Place.Own { ChoicesScreen(setting.title, kind.options, kind.values) { change(SettingValue.Choices(it)) } })
        }
    }
}

@Composable
private fun ValueLine(setting: SourceSetting, value: String, onClick: () -> Unit) = FormLine(enabled = setting.enabled, onClick = onClick) {
    Titles(setting.title, setting.summary, Modifier.weight(1f))
    Text(value, Modifier.widthIn(max = 140.dp), color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
}

@Composable
private fun OneChoiceScreen(title: String, options: List<SettingOption>, value: String?, change: (String) -> Unit) {
    val back = LocalBack.current
    Screen(title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                options.forEach { option ->
                    row {
                        FormLine(onClick = {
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
private fun ChoicesScreen(title: String, options: List<SettingOption>, values: List<String>, change: (List<String>) -> Unit) {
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
