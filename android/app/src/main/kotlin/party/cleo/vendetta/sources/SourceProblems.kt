package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.core.SourceProblem
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Sources that failed the last time, and those that series still need but that are gone. */
// parity: sources.problems
fun LazyListScope.sourceProblems(place: SourcePlace, problems: List<SourceProblem>, changed: suspend () -> Unit) {
    if (problems.isNotEmpty()) group(T.sources.problems, T.sources.problemsText) { problems.forEach { row { ProblemRow(place, it, changed) } } }
}

@Composable
private fun ProblemRow(place: SourcePlace, problem: SourceProblem, changed: suspend () -> Unit) {
    val app = app
    var isTrying by remember(problem) { mutableStateOf(false) }
    HoldMenu(!problem.isMissing, {
        Item(T.sources.dismiss, R.drawable.ic_close) {
            app.core.attempt { forgetSourceProblem(place, problem.source) }
            app.scope.launch { changed() }
        }
    }) { hold ->
        FormLine(onHold = hold, onClick = hold) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Text(problem.name)
                Text(problem.reason, style = Fonts.caption, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
                if (problem.series > 0uL) Text(T.sources.neededBy(problem.series.toLong()), style = Fonts.caption, color = palette.muted)
            }
            if (problem.isMissing) return@FormLine
            if (isTrying) Box { CircularProgressIndicator(Modifier.size(22.dp), palette.muted, 2.dp) }
            else BarButton(T.common.tryAgain) {
                isTrying = true
                app.scope.launch {
                    // It says itself how it went.
                    failure { app.ask { checkSource(place, problem.source) } }
                    changed()
                    isTrying = false
                }
            }
        }
    }
}
