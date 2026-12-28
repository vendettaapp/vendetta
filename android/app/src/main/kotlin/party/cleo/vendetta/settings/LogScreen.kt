package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogContent
import party.cleo.vendetta.core.LogEntry
import party.cleo.vendetta.core.LogFilter
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.LogSharing
import party.cleo.vendetta.core.clearLog
import party.cleo.vendetta.core.logRevision
import party.cleo.vendetta.core.readLog
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

private const val PAGE_SIZE = 200

/** What the app did, newest first, to read or to give to someone who can help. */
// parity: settings.log
@Composable
fun LogScreen() {
    var showsOnlyProblems by remember { mutableStateOf(false) }
    var area by remember { mutableStateOf<LogArea?>(null) }
    var search by remember { mutableStateOf("") }
    var limit by remember { mutableIntStateOf(PAGE_SIZE) }
    var content by remember { mutableStateOf<LogContent?>(null) }
    var selected by remember { mutableStateOf<LogEntry?>(null) }
    var isClearing by remember { mutableStateOf(false) }
    var isSharingEverything by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val share = { sharing: LogSharing -> scope.launch { Logbook.share(context, sharing) }; Unit }
    /** Any change of the filter begins at the newest again. */
    val changeFilter = { change: () -> Unit ->
        change()
        limit = PAGE_SIZE
        list.requestScrollToItem(0)
    }
    // Reads the log, and again whenever something was added.
    LaunchedEffect(showsOnlyProblems, area, search, limit) {
        var known: ULong? = null
        while (true) {
            val revision = logRevision()
            if (revision != known) {
                content = withContext(Dispatchers.IO) { readLog(LogFilter(showsOnlyProblems, area, search, limit.toUInt())) }
                // Otherwise the list stays with what was the newest before.
                if (list.firstVisibleItemIndex == 0 && !list.isScrollInProgress) list.requestScrollToItem(0)
                known = revision
            }
            delay(1000)
        }
    }
    val needsMore by remember { derivedStateOf { content?.hasMore == true && (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= list.layoutInfo.totalItemsCount - 10 } }
    LaunchedEffect(needsMore) { if (needsMore) limit += PAGE_SIZE }

    Screen(T.settings.log, actions = {
        val isFiltered = showsOnlyProblems || area != null
        BarMenuButton(T.library.filter, R.drawable.ic_filter_list, if (isFiltered) Modifier.semantics { stateDescription = T.library.filtersAreOn } else Modifier) {
            Item(T.log.problemsOnly, R.drawable.ic_error, checked = showsOnlyProblems) { changeFilter { showsOnlyProblems = !showsOnlyProblems } }
            Gap()
            Choices(listOf<Pair<LogArea?, String>>(null to T.log.allAreas) + content?.areas.orEmpty().map { it to Texts.observed(it.label()) }, area) { changeFilter { area = it } }
        }
        BarMenuButton(T.common.options, R.drawable.ic_more_vert) {
            content?.let { ShareItems(it, share) { isSharingEverything = true } }
            Gap()
            Item(T.log.clearLog, R.drawable.ic_delete, destructive = true) { isClearing = true }
        }
    }, below = { SearchField(search, { changeFilter { search = it } }, T.search.search) }) { padding ->
        val shown = content ?: return@Screen Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }
        if (shown.entries.isEmpty()) return@Screen Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) {
            EmptyView(if (showsOnlyProblems && search.isEmpty()) T.log.noProblems else T.log.noEntriesFound, R.drawable.ic_filter_list, T.log.noEntriesFoundText)
        }
        val days = remember(shown) { shown.entries.groupBy { Dates.day(it.timestamp / 1000) } }
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            days.forEach { (day, entries) -> group(Dates.name(day)) { entries.forEach { entry -> row(key = entry.id) { LogRow(entry) { selected = entry } } } } }
        }
    }
    selected?.let { entry -> LogEntrySheet(entry) { selected = null } }
    if (isClearing) ConfirmDialog(T.log.clearLogQuestion, T.log.clearLogText, T.log.clearLog, onClosed = { isClearing = false }) { clearLog() }
    if (isSharingEverything) ConfirmDialog(T.log.shareEverythingQuestion, T.log.shareEverythingText, T.log.shareEverything, onClosed = { isSharingEverything = false }) { share(LogSharing.EVERYTHING) }
}

/** The log would tell others what is read here, and with the details of requests even more. The safest is always the first. */
@Composable
private fun MenuScope.ShareItems(content: LogContent, share: (LogSharing) -> Unit, askForEverything: () -> Unit) {
    val hasDetails = content.hasPrivateDetails
    if (!content.mentionsSeries && !hasDetails) return Item(T.everything.share, R.drawable.ic_share) { share(LogSharing.PLAIN) }
    Item(T.settings.shareWithoutTitles, R.drawable.ic_share) { share(LogSharing.PLAIN) }
    Item(if (hasDetails) T.log.shareWithoutPrivateDetails else T.settings.shareWithTitles, R.drawable.ic_share) { share(LogSharing.WITH_TITLES) }
    if (hasDetails) Item(T.log.shareEverything, R.drawable.ic_error) { askForEverything() }
}

/** The time, the area, how serious it is, and how often it happened. */
private val LogEntry.heading: String get() {
    val level = when (level) {
        LogLevel.PROBLEM -> T.log.problem
        LogLevel.WARNING -> T.log.warning
        LogLevel.DETAIL -> T.log.detail
        LogLevel.NORMAL -> null
    }
    val repeated = if (count > 1u) T.log.repeated(count.toInt(), time = Dates.timeWithSeconds(lastTimestamp / 1000)) else null
    return listOfNotNull(Dates.timeWithSeconds(timestamp / 1000), Texts.observed(area.label()), level, repeated).joinToString(" · ")
}

@Composable
private fun LogRow(entry: LogEntry, open: () -> Unit) = FormRowLayout(onClick = open) {
    Box(Modifier.size(20.dp), Alignment.Center) {
        when (entry.level) {
            LogLevel.PROBLEM -> Symbol(R.drawable.ic_error, size = 20.dp, tint = palette.destructive)
            LogLevel.WARNING -> Symbol(R.drawable.ic_warning_fill, size = 20.dp, tint = palette.text)
            LogLevel.NORMAL, LogLevel.DETAIL -> if (entry.isStart) Symbol(R.drawable.ic_info, size = 20.dp, tint = palette.muted)
        }
    }
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
        Text(entry.heading, style = Fonts.caption, color = palette.muted)
        Text(entry.text, style = Fonts.footnote, maxLines = 4, overflow = TextOverflow.Ellipsis)
    }
}

/** All of an entry, to read and copy. */
@Composable
private fun LogEntrySheet(entry: LogEntry, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    val context = LocalContext.current
    SheetBar(
        Dates.name(Dates.day(entry.timestamp / 1000)),
        leading = { BarIconButton(T.common.copy, R.drawable.ic_content_copy) { Browser.copy(context, "${entry.heading}\n${entry.text}") } },
        trailing = { BarTextButton(T.common.done, onClick = close) },
    )
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(20.dp), Arrangement.spacedBy(12.dp)) {
        Text(entry.heading, style = Fonts.footnote, color = palette.muted)
        SelectionContainer { Text(entry.text, style = Fonts.footnote.copy(fontFamily = FontFamily.Monospace)) }
        if (entry.hasPrivateDetails) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Symbol(R.drawable.ic_error, size = 18.dp, tint = palette.muted)
            Text(T.log.hasPrivateDetails, style = Fonts.footnote, color = palette.muted)
        }
    }
}
