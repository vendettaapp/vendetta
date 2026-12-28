package party.cleo.vendetta.library

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.take
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group
import party.cleo.vendetta.sources.SiteCheck

/** Series that couldn't be refreshed, by source and reason. */
// parity: library.refresh-problems
@Composable
fun RefreshProblemsScreen(library: LibraryModel) {
    val app = app
    val perform = LocalActionHandler.current
    val back = LocalBack.current
    val problems = library.refreshProblems
    var isRetrying by remember { mutableStateOf(false) }
    LaunchedEffect(problems.isEmpty()) { if (problems.isEmpty()) back() }
    fun tryAgain(check: String? = null) = app.scope.launch {
        isRetrying = true
        SiteCheck.open(check)
        library.refresh(force = true)
        isRetrying = false
    }
    Screen(T.library.notRefreshedTitle) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group {
                row {
                    ButtonRow(T.library.tryAgain, enabled = !isRetrying) { tryAgain() }
                }
            }
            problems.forEach { problem ->
                group(problem.sourceName, problem.reason) {
                    problem.suggestedAction?.let { step ->
                        val check = (step.target as? RecoveryTarget.Challenge)?.url
                        // After the check, the series can be refreshed.
                        row { ButtonRow(step.label, enabled = !isRetrying) { if (check == null) step.target.take(app, perform) else tryAgain(check) } }
                    }
                    problem.series.forEach { item ->
                        row { FormRowLayout(onClick = { perform.series(item) }) { SeriesLine(item.cover, item.title, "", Modifier.weight(1f), item.mature) } }
                    }
                }
            }
        }
    }
}
