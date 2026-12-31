package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.take
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceHealth
import party.cleo.vendetta.core.SourceState
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** How well each source works, with a test that asks them one after the other. */
// parity: sources.test
@Composable
fun SourceTestScreen(place: SourceBackend) {
    val app = app
    // The test ends with the screen.
    val scope = rememberCoroutineScope()
    var sources by remember { mutableStateOf<List<SourceHealth>?>(null) }
    /** The source that is asked right now. */
    var testedSource by remember { mutableStateOf<String?>(null) }
    var test by remember { mutableStateOf<Job?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    LaunchedEffect(place) {
        failure { sources = app.runInBackground { sourceHealth(place) } }?.let {
            error = it
            sources = sources.orEmpty()
        }
    }
    fun stop() {
        test?.cancel()
        test = null
        testedSource = null
    }
    fun start(tested: List<ReadingSource>) {
        test = scope.launch {
            for (source in tested) {
                testedSource = source.id
                // Without a connection, the other sources wouldn't answer either.
                error = failure {
                    val health = app.runInBackground { testSource(source) }
                    sources = sources?.map { if (it.source.id == source.id) health else it }
                }
                if (error != null) break
            }
            test = null
            testedSource = null
        }
    }
    Screen(T.health.testSources) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            val shown = sources ?: return@LazyColumn item { Spinner() }
            group(footer = T.health.testText) {
                row {
                    FormRowLayout {
                        if (test == null) Pill(T.health.start, icon = R.drawable.ic_play_arrow_fill, enabled = shown.isNotEmpty()) { start(shown.map { it.source }) }
                        else Pill(T.health.stop, icon = R.drawable.ic_close) { stop() }
                    }
                }
            }
            if (shown.isNotEmpty()) group { shown.forEach { health -> row { HealthRow(health, testedSource == health.source.id, if (test == null) ({ start(listOf(health.source)) }) else null) } } }
        }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun HealthRow(health: SourceHealth, isTested: Boolean, test: (() -> Unit)?) = LongPressMenu(test != null, { Item(T.common.tryAgain, R.drawable.ic_refresh) { test?.invoke() } }) { hold ->
    val app = app
    val perform = LocalActionHandler.current
    FormRowLayout(onHold = hold, onClick = hold) {
        Column(Modifier.weight(1f).padding(vertical = 4.dp), Arrangement.spacedBy(4.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                SourceLabel(health.source, Modifier.weight(1f))
                if (isTested) CircularProgressIndicator(Modifier.size(20.dp), palette.muted, 2.dp) else {
                    Text(health.label, style = Fonts.caption, color = palette.muted)
                    val (icon, color) = when (health.state) {
                        SourceState.UNKNOWN -> R.drawable.ic_help to palette.muted
                        SourceState.WORKING -> R.drawable.ic_check_circle_fill to Color(0xff34c759)
                        SourceState.SLOW -> R.drawable.ic_schedule to Color(0xffff9500)
                        SourceState.NEEDS_CHECK -> R.drawable.ic_help to Color(0xffff9500)
                        SourceState.FAILING -> R.drawable.ic_error to palette.destructive
                    }
                    Symbol(icon, size = 20.dp, tint = color)
                }
            }
            (listOfNotNull(health.error?.summary) + health.details).forEach { Text(it, style = Fonts.caption, color = palette.muted) }
            health.error?.suggestedAction?.takeIf { it.target !is RecoveryTarget.Sources }?.let { step -> Pill(step.label, height = 34.dp) { step.target.take(app, perform) } }
        }
    }
}
