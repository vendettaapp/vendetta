package party.cleo.vendetta.comments

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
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
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.CommentTarget
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.RowIcon
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.settings.AvailableTrackerRow

/** Which sites they come from, for series and for chapters. */
// parity: comments.provider
@Composable
fun CommentsSettings() {
    val app = app
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    // It goes up with every change here.
    val providers = remember(app.contentRevision) { app.core.logErrors { commentsProviders() }.orEmpty() }
    val more = remember(app.contentRevision) { app.core.logErrors { fetchAvailableCommentsProviders() }.orEmpty().filter { offer -> providers.none { it.id == offer.id } } }
    val hidden = remember(app.contentRevision) { app.core.logErrors { commentFilters() } }
    /** As they are being typed. */
    var words by rememberSaveable { mutableStateOf(hidden?.hiddenWords.orEmpty()) }
    fun change(work: suspend Vendetta.() -> Unit) {
        isBusy = true
        app.scope.launch {
            error = failure { app.updateCommentSettings(work) }
            isBusy = false
        }
    }
    fun LazyListScope.shown(place: CommentTarget, title: String, footer: String?, isOn: (CommentsProvider) -> Boolean?) {
        val here = providers.filter { isOn(it) != null }
        if (here.isNotEmpty()) group(title, footer) {
            here.forEach { site ->
                row {
                    LongPressMenu(menu = { Item(T.common.remove, R.drawable.ic_delete, destructive = true) { change { removeCommentsProvider(site.id) } } }) { hold ->
                        SwitchRow(site.name, isOn(site) == true, !isBusy, site.description, picture = { ProviderIcon(site, 30.dp) }, onHold = hold) { on -> change { setCommentsEnabled(site.id, place, on) } }
                    }
                }
            }
        }
    }
    Screen(T.comments.comments) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            shown(CommentTarget.SERIES, T.comments.onSeries, null) { it.showsOnSeries }
            shown(CommentTarget.CHAPTERS, T.comments.onChapters, T.android.holdOneToRemoveIt) { it.showsOnChapters }
            // parity: comments.hide
            if (providers.isNotEmpty()) group(T.comments.hidden, T.comments.hiddenText) {
                row { TextRow(T.comments.words, words, T.comments.wordsHint, KeyboardOptions(autoCorrectEnabled = false)) { words = it } }
                hidden?.hiddenAuthors.orEmpty().forEach { person ->
                    row {
                        val takeBack = { change { setCommentAuthorHidden(person, false) } }
                        LongPressMenu(menu = { Item(T.common.remove, R.drawable.ic_delete, destructive = true, onClick = takeBack) }) { hold ->
                            FormRowLayout(onHold = hold, onClick = {}) {
                                RowIcon(R.drawable.ic_visibility_off)
                                Text(person)
                            }
                        }
                    }
                }
            }
            if (more.isNotEmpty()) group(T.common.more) {
                more.forEach { offer -> row { FormRowLayout(enabled = !isBusy) { AvailableTrackerRow(offer, 30.dp, Fonts.body, !isBusy) { change { installCommentsProvider(offer.id, offer.repository) } } } } }
            }
        }
    }
    // Not with every letter.
    DisposableEffect(Unit) { onDispose { if (words != app.core.logErrors { commentFilters() }?.hiddenWords) change { setHiddenCommentWords(words) } } }
    ErrorDialog(error) { error = null }
}
