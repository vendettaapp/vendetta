package party.cleo.vendetta.sources

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LocalFileSeries
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelAndValue
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Comics that the user has as files. */
// parity: sources.files
@Composable
fun LocalFilesScreen() {
    val app = app
    val perform = LocalActionHandler.current
    val files = app.files
    var removing by remember { mutableStateOf<LocalFileSeries?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { if (it.isNotEmpty()) files.add(it) }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { if (it != null) files.add(it) }
    Screen(T.files.files) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val progress = files.progress
            group(footer = T.files.help) {
                if (progress != null) row {
                    FormRowLayout {
                        Text(if (progress.total == 0) T.files.looking else T.files.adding(number = progress.number, total = progress.total), Modifier.weight(1f))
                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                    }
                } else {
                    // Many file managers don't know what a CBZ is.
                    row { ButtonRow(T.files.addFiles, R.drawable.ic_add) { pick.launch(arrayOf("*/*")) } }
                    row { ButtonRow(T.files.addFolder, R.drawable.ic_folder) { pickFolder.launch(null) } }
                }
            }
            if (files.all.isNotEmpty()) group(T.counts.series(files.all.size)) {
                files.all.forEach { series ->
                    row {
                        LongPressMenu(menu = {
                            Item(T.downloads.openSeries, R.drawable.ic_book) { app.showSourceSeries(series.listedId) }
                            Item(T.common.delete, R.drawable.ic_delete, destructive = true) { removing = series }
                        }) { hold ->
                            FormRowLayout(onHold = hold, onClick = { perform.open(Place.Own { LocalSeriesScreen(series.id) }) }) {
                                SeriesLine(series.cover, series.title, "${T.counts.chapters(series.chapters.size)} · ${Texts.size(series.size.toLong())}", Modifier.weight(1f))
                                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                            }
                        }
                    }
                }
            }
        }
    }
    files.report?.let { report ->
        val close = { files.report = null }
        if (report.series == null) NoticeDialog(listOfNotNull(report.text.title, report.text.text).joinToString("\n"), close)
        else ConfirmDialog(report.text.title, report.text.text, T.downloads.openSeries, destructive = false, onClosed = close, cancel = T.common.ok) {
            app.showSourceSeries(report.series)
        }
    }
    removing?.let { series -> ConfirmDelete(series, { removing = null }) { error = it } }
    ErrorDialog(error) { error = null }
}

/** One series of them. */
@Composable
private fun LocalSeriesScreen(id: String) {
    val app = app
    val back = LocalBack.current
    val series = app.files.all.firstOrNull { it.id == id }
    var isRenaming by remember { mutableStateOf(false) }
    var isRemoving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    // Deleted, or part of another one now.
    LaunchedEffect(series == null) { if (series == null) back() }
    if (series == null) return
    Screen(series.title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.files.renameText) {
                row { ButtonRow(T.downloads.openSeries, R.drawable.ic_book) { app.showSourceSeries(series.listedId) } }
                row { ButtonRow(T.files.rename, R.drawable.ic_edit) { isRenaming = true } }
            }
            group(T.counts.chapters(series.chapters.size)) {
                series.chapters.forEach { chapter ->
                    row {
                        LongPressMenu(menu = {
                            Item(T.common.delete, R.drawable.ic_delete, destructive = true) { app.scope.launch { error = failure { app.files.remove(series, listOf(chapter.id)) } } }
                        }) { hold ->
                            FormRowLayout(onHold = hold, onClick = hold) {
                                LabelAndValue(chapter.name, Texts.size(chapter.size.toLong()), Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
            group { row { ButtonRow(T.files.deleteSeries, destructive = true) { isRemoving = true } } }
        }
    }
    if (isRenaming) TextPromptDialog(T.files.rename, button = T.common.save, initial = series.title, onClosed = { isRenaming = false }) { title ->
        app.scope.launch { error = failure { app.files.rename(series, title) } }
    }
    if (isRemoving) ConfirmDelete(series, { isRemoving = false }) { error = it }
    ErrorDialog(error) { error = null }
}

@Composable
private fun ConfirmDelete(series: LocalFileSeries, onClosed: () -> Unit, failed: (CoreException?) -> Unit) {
    val app = app
    ConfirmDialog(T.files.deleteQuestion(series.title), T.files.deleteText, T.common.delete, onClosed = onClosed) {
        app.scope.launch { failed(failure { app.files.remove(series) }) }
    }
}
