package party.cleo.vendetta.library

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.SeriesKind
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.splitWords
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.TextRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.GenreColorsScreen

/** Which series don't show in lists and search. */
// parity: page.hide-kinds, page.hide-words
@Composable
fun HiddenSeriesScreen(tracker: Tracker) {
    val app = app
    val perform = LocalActionHandler.current
    val options = AppSettings.options
    val items = remember(AppSettings.revision) { app.core.logErrors { ignoredSeries(tracker.id) }.orEmpty() }
    /** As they are being typed. */
    var words by rememberSaveable { mutableStateOf(options.hiddenWords.joinToString()) }
    Screen(T.categories.hiddenSeries) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(T.hiding.types, T.hiding.typesText) {
                SeriesKind.entries.forEach { kind ->
                    row {
                        SwitchRow(Texts.observed(kind.label()), kind !in options.hiddenKinds) { on ->
                            AppSettings.update { it.copy(hiddenKinds = if (on) it.hiddenKinds - kind else it.hiddenKinds + kind) }
                            app.hidingChanged()
                        }
                    }
                }
            }
            group(footer = T.hiding.wordsText) {
                row { TextRow(T.comments.words, words, T.comments.wordsHint, KeyboardOptions(autoCorrectEnabled = false)) { words = it } }
                row {
                    val genres = options.hiddenGenres[tracker.id].orEmpty().size
                    LinkRow(T.genres.genres, detail = if (genres > 0) Texts.number(genres) else null) { perform.open(Place.Own { GenreColorsScreen(tracker) }) }
                }
            }
            group(if (items.isEmpty()) null else T.hiding.byYou, T.settings.hiddenWithHideThisSeriesIn) {
                items.forEach { item ->
                    row {
                        FormRowLayout(onClick = { perform.series(item) }) {
                            SeriesLine(item.cover, item.title, "", Modifier.weight(1f), item.mature)
                            BarTextButton(T.categories.showAgain) { app.unhide(item) }
                        }
                    }
                }
            }
        }
    }
    // Not with every letter.
    DisposableEffect(Unit) {
        onDispose {
            val new = splitWords(words)
            if (new == AppSettings.options.hiddenWords) return@onDispose
            AppSettings.update { it.copy(hiddenWords = new) }
            app.hidingChanged()
        }
    }
}
