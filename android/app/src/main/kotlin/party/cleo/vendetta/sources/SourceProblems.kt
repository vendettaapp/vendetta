package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.take
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceProblem
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Sources that failed the last time, and those that series still need but that are gone. */
// parity: sources.problems
fun LazyListScope.sourceProblems(
    place: SourceBackend, problems: List<SourceProblem>, changed: suspend () -> Unit,
    /** Opens the screen that moves its series. Nothing without another source to move them to. */ move: ((SourceProblem) -> Unit)? = null,
) {
    if (problems.isNotEmpty()) group(T.sources.problems, T.sources.problemsText) { problems.forEach { row { ProblemRow(place, it, changed, move) } } }
}

/** Get Sources is right above, and the server's settings too. */
private val RecoveryTarget.opensThisScreen get() = when (this) {
    is RecoveryTarget.Sources, is RecoveryTarget.Server -> true
    is RecoveryTarget.Challenge, is RecoveryTarget.Website, is RecoveryTarget.SystemSettings, is RecoveryTarget.Downloads,
    is RecoveryTarget.MatureContentSetting -> false
}

@Composable
private fun ProblemRow(place: SourceBackend, problem: SourceProblem, changed: suspend () -> Unit, move: ((SourceProblem) -> Unit)?) {
    val app = app
    val perform = LocalActionHandler.current
    var isTrying by remember(problem) { mutableStateOf(false) }
    LongPressMenu(!problem.isMissing, {
        Item(T.sources.dismiss, R.drawable.ic_close) {
            app.core.showErrors { dismissSourceProblem(place, problem.source) }
            app.scope.launch { changed() }
        }
    }) { hold ->
        FormRowLayout(onHold = hold, onClick = hold) {
            Column(Modifier.weight(1f).padding(vertical = 4.dp), Arrangement.spacedBy(2.dp)) {
                Text(problem.error.title)
                if (problem.error.text.isNotEmpty()) Text(problem.error.text, style = Fonts.caption, color = palette.muted)
                if (problem.seriesCount > 0uL) Text(T.sources.neededBy(problem.seriesCount.toLong()), style = Fonts.caption, color = palette.muted)
                // parity: sources.problems-ways
                val step = problem.error.suggestedAction?.takeIf { !it.target.opensThisScreen }
                Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    if (isTrying) CircularProgressIndicator(Modifier.size(22.dp), palette.muted, 2.dp)
                    else if (step != null) Pill(step.label, height = 34.dp) { step.target.take(app, perform) }
                    else if (!problem.isMissing) Pill(T.common.tryAgain, height = 34.dp) {
                        isTrying = true
                        app.scope.launch {
                            // It says itself how it went.
                            failure { app.runInBackground { checkSource(place, problem.source) } }
                            changed()
                            isTrying = false
                        }
                    }
                    if (move != null && problem.seriesCount > 0uL) Pill(T.sources.moveSeries, height = 34.dp) { move(problem) }
                }
            }
        }
    }
}
