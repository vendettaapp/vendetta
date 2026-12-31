package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import java.util.Locale
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.idsByName
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.series.languageName
import party.cleo.vendetta.settings.AppSettings

/** Which languages' sources to show. Some extensions bring one source for each of a hundred languages. */
object SourceLanguages {
    val selected get() = AppSettings.options.sourceLanguages.toSet().ifEmpty { setOf("en", Locale.getDefault().language) }
    fun setSelected(code: String, isOn: Boolean) = (if (isOn) selected + code else selected - code).sorted().let { new -> AppSettings.update { it.copy(sourceLanguages = new) } }
    fun shows(language: String) = language == "all" || language in selected
    fun name(code: String) = if (code == "all") T.everything.multilingual else languageName(code)
}

@Composable
fun LanguagesScreen(all: Set<String>) {
    val codes = remember { idsByName((all + SourceLanguages.selected).associateWith(SourceLanguages::name)) }
    Screen(T.sources.languages) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group { codes.forEach { code -> row { SwitchRow(SourceLanguages.name(code), code in SourceLanguages.selected) { SourceLanguages.setSelected(code, it) } } } }
        }
    }
}
