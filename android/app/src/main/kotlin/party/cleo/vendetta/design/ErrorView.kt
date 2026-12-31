package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.take
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.sources.SiteCheck

/** Something is loading, or nothing is there. */
@Composable
fun Spinner(modifier: Modifier = Modifier) =
    Box(modifier.fillMaxWidth().heightIn(min = 60.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(28.dp), palette.muted, 3.dp) }

@Composable
fun EmptyView(title: String, @DrawableRes icon: Int, text: String? = null, modifier: Modifier = Modifier, action: @Composable () -> Unit = {}) {
    Column(modifier.readableInCenter().padding(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Symbol(icon, size = 44.dp, tint = palette.muted)
        Text(title, style = Fonts.headline, textAlign = TextAlign.Center)
        if (text != null) Text(text, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        action()
    }
}

@Composable
fun NoResults(query: String) = EmptyView(T.android.noResultsFor(query), R.drawable.ic_search, T.android.checkTheSpelling, Modifier.padding(top = 60.dp))

/** Above something older that still shows because the new one didn't come. Without it the user would think that nothing is new. */
// parity: page.old
@Composable
fun OutdatedNotice(
    error: CoreException, loadedAt: Long?,
    /** What to say instead of the reason alone. */
    text: String? = null,
    retry: suspend () -> Unit,
) {
    val app = app
    val perform = LocalActionHandler.current
    val said = remember(error) { describeError(error) }
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = 12.dp), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
        val message = text ?: loadedAt?.let { T.failures.lastLoaded(date = Dates.age(it), reason = said.summary) } ?: said.summary
        Text(message, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
        said.suggestedAction?.let { step ->
            Text(step.label, Modifier.clickable {
                val check = error.check ?: return@clickable step.target.take(app, perform)
                app.scope.launch {
                    SiteCheck.open(check)
                    retry()
                }
            }.padding(vertical = 4.dp), style = Fonts.footnote.semibold)
        }
    }
}

@Composable
fun ErrorView(error: CoreException, modifier: Modifier = Modifier, compact: Boolean = false, retry: suspend () -> Unit) {
    val app = app
    val perform = LocalActionHandler.current
    val said = remember(error) { describeError(error) }
    // Nothing went wrong, and trying again wouldn't help.
    val isNew = error is CoreException.NoSources
    val scope = rememberCoroutineScope()
    var isBusy by remember { mutableStateOf(false) }
    Column(modifier.readableInCenter().padding(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        if (!compact) Symbol(if (said.isConnectionProblem) R.drawable.ic_wifi_off else if (isNew) R.drawable.ic_search else R.drawable.ic_error, size = 44.dp, tint = palette.muted)
        Text(said.title, style = Fonts.headline, textAlign = TextAlign.Center)
        if (said.text.isNotEmpty()) Text(said.text, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        FlowRow(Modifier.padding(top = 4.dp), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Arrangement.spacedBy(8.dp)) {
            // A check is what stands in the way, so there is nothing else to do.
            if (!isNew) Pill(if (isBusy) T.page.trying else if (error.check == null) T.common.tryAgain else T.common.openCheck, enabled = !isBusy) {
                scope.launch {
                    isBusy = true
                    SiteCheck.open(error.check)
                    retry()
                    isBusy = false
                }
            }
            said.suggestedAction?.takeIf { error.check == null }?.let { step -> Pill(step.label) { step.target.take(app, perform) } }
        }
    }
}
