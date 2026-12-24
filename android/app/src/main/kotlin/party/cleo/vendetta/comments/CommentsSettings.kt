package party.cleo.vendetta.comments

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.CommentPlace
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.reader.name
import party.cleo.vendetta.settings.OfferLine

/** Which sites they come from, for series and for chapters. */
// parity: comments.provider
@Composable
fun CommentsSettings() {
    val app = app
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    // It goes up with every change here.
    val providers = remember(app.generation) { app.core.quietly { commentsProviders() }.orEmpty() }
    val more = remember(app.generation) { app.core.quietly { availableCommentsProviders() }.orEmpty().filter { offer -> providers.none { it.id == offer.id } } }
    fun change(work: suspend Vendetta.() -> Unit) {
        isBusy = true
        app.scope.launch {
            error = failure { app.changeComments(work) }
            isBusy = false
        }
    }
    fun LazyListScope.shown(place: CommentPlace, title: String, footer: String?, isOn: (CommentsProvider) -> Boolean?) {
        val here = providers.filter { isOn(it) != null }
        if (here.isNotEmpty()) group(title, footer) {
            here.forEach { site ->
                row {
                    HoldMenu(menu = { Item(T.common.remove, R.drawable.ic_delete, destructive = true) { change { removeCommentsProvider(site.id) } } }) { hold ->
                        SwitchRow(site.name, isOn(site) == true, !isBusy, site.description, picture = { ProviderIcon(site, 30.dp) }, onHold = hold) { on -> change { showComments(site.id, place, on) } }
                    }
                }
            }
        }
    }
    Screen(T.comments.comments) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            shown(CommentPlace.SERIES, T.comments.onSeries, null) { it.onSeries }
            shown(CommentPlace.CHAPTERS, T.comments.onChapters, T.android.holdOneToRemoveIt) { it.onChapters }
            if (more.isNotEmpty()) group(T.common.more) {
                more.forEach { offer -> row { FormLine(enabled = !isBusy) { OfferLine(offer, 30.dp, Fonts.body, !isBusy) { change { installCommentsProvider(offer.id, offer.repository) } } } } }
            }
        }
    }
    ErrorDialog(error) { error = null }
}
