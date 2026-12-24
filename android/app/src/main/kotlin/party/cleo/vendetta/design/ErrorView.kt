package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.host
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.sources.SiteCheck

/** Something is loading, or nothing is there. */
@Composable
fun Spinner(modifier: Modifier = Modifier) =
    Box(modifier.fillMaxWidth().heightIn(min = 60.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(28.dp), palette.muted, 3.dp) }

@Composable
fun EmptyView(title: String, @DrawableRes icon: Int, text: String? = null, modifier: Modifier = Modifier, action: @Composable () -> Unit = {}) {
    Column(modifier.fillMaxWidth().padding(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Symbol(icon, size = 44.dp, tint = palette.muted)
        Text(title, style = Fonts.headline, textAlign = TextAlign.Center)
        if (text != null) Text(text, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        action()
    }
}

@Composable
fun NoResults(query: String) = EmptyView(T.android.noResultsFor(query), R.drawable.ic_search, T.android.checkTheSpelling, Modifier.padding(top = 60.dp))

@Composable
fun ErrorView(error: CoreException, modifier: Modifier = Modifier, compact: Boolean = false, retry: suspend () -> Unit) {
    val scope = rememberCoroutineScope()
    var isBusy by remember { mutableStateOf(false) }
    Column(modifier.fillMaxWidth().padding(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        if (!compact) Symbol(R.drawable.ic_wifi_off, size = 34.dp, tint = palette.muted)
        Text(error.title, style = Fonts.headline)
        Text(error.detail, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        Pill(if (isBusy) T.page.trying else if (error.check == null) T.page.tryAgain else T.common.openCheck, Modifier.padding(top = 4.dp), enabled = !isBusy) {
            scope.launch {
                isBusy = true
                SiteCheck.allow(error.check?.host())
                retry()
                isBusy = false
            }
        }
    }
}
