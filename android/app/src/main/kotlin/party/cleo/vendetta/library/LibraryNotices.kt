package party.cleo.vendetta.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.SendProgress
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette

@Composable
fun SignedOut(tracker: Tracker) = LabelValueLayout(
    Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(bottom = 8.dp),
    label = { Text(T.library.youreSignedOutChangesStay, style = Fonts.footnote, color = palette.muted) },
) { SignInButton(tracker, T.library.signIn, height = Sizes.chip) }

/** Series that the tracker lost. */
@Composable
fun RemovedSeriesNotice(count: Int, open: () -> Unit) = Row(Modifier.clickable(onClick = open).padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_help, size = 16.dp, tint = palette.muted)
    Text(T.library.gone(count), style = Fonts.footnote, color = palette.muted)
    Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
}

/** Series whose sources didn't answer. */
@Composable
fun RefreshProblemsNotice(count: Int, open: () -> Unit) = Row(Modifier.clickable(role = Role.Button, onClick = open).padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_error, size = 16.dp, tint = palette.muted)
    Text(T.library.notRefreshed(count), style = Fonts.footnote, color = palette.muted)
    Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
}

/** Changes that the tracker doesn't have yet. */
@Composable
fun PendingChangesNotice(changes: Int, progress: SendProgress?, open: () -> Unit) = Column(Modifier.clickable(role = Role.Button, onClick = open).padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
    progress?.let { SendProgressBar(it) }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Symbol(R.drawable.ic_sync, size = 16.dp, tint = palette.muted)
        Text(T.library.changesWaiting(changes), style = Fonts.footnote, color = palette.muted)
        Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
    }
}
