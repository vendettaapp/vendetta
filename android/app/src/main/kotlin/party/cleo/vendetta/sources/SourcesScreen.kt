package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.DnsProvider
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceProblem
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.TileView
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.series.FindSourcesScreen
import party.cleo.vendetta.series.MigrateSeriesScreen
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.toggled

fun List<ReadingSource>.pinnedFirst() = partition { it.id in AppSettings.options.pinnedSources }.let { (pinned, others) -> pinned + others }

/** What there is to read from. Extensions run on this device; servers and the user's own files are extras. */
// parity: sources.list, sources.tracker
@Composable
fun SourcesScreen(/** Of the server that has them, which is behind the one for this device. */ id: String? = null) {
    val app = app
    val perform = LocalActionHandler.current
    val server = app.servers.firstOrNull { it.id == id }
    // Also one that isn't connected anymore.
    val known = server ?: remember(id, app.servers) { id?.let { app.core.logErrors { server(it) } } }
    val place = known?.kind?.sourceBackend() ?: SourceBackend.DEVICE
    val isReady = if (id == null) app.canRunExtensions else server != null
    var sources by kept("sources") { mutableStateOf<List<ReadingSource>?>(null) }
    var problems by kept("problems") { mutableStateOf(emptyList<SourceProblem>()) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val load: suspend () -> Unit = {
        if (isReady) failure {
            sources = app.runInBackground { readingSources(place) }
            problems = app.runInBackground { sourceProblems(place) }.filter { place != SourceBackend.MEDIA_SERVER || it.source == id }
        }?.let {
            error = it
            sources = sources.orEmpty()
        }
    }
    // Runs again after coming back, when extensions may have changed.
    LaunchedEffect(server) {
        if (!isReady) sources = null
        load()
    }
    Screen(known?.name ?: T.sources.readingSources, refresh = load) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            if (server != null) connected(server) { error = it } else if (known != null) item { ConnectServer(known) }
            if (isReady && place == SourceBackend.MEDIA_SERVER) sourceProblems(place, problems, load)
            else if (isReady) {
                group(footer = if (sources?.isEmpty() == true) T.sources.addARepositoryThenGet else null) {
                    val updates = app.extensionUpdates.takeIf { place == app.defaultBackend && it > 0 }
                    row(hasTile = true) { LinkRow(T.sources.getSources, Tile.extensions, detail = updates?.toString()) { perform.open(Place.Own { ExtensionsScreen(place) }) } }
                    row(hasTile = true) { LinkRow(T.sources.sourceRepositories, Tile.repositories) { perform.open(Place.Own { ExtensionRepositoriesScreen(place) }) } }
                }
                val known = sources
                val targets = known.orEmpty().filter { SourceLanguages.shows(it.language) }.pinnedFirst()
                // Sources as a tracker see the series of all.
                val all = app.trackers.firstOrNull { it.isBuiltIn }
                sourceProblems(place, problems, load, if (targets.isEmpty() || all == null) null else ({ problem -> perform.open(Place.Own { MigrateSeriesScreen(targets, all, problem.source) }) }))
                sources(place, sources) { error = it }
                val tracker = app.tracker
                if (place == app.defaultBackend && !known.isNullOrEmpty()) group(footer = T.settings.linkSourcesAutomaticallyText) {
                    row { SwitchRow(T.settings.linkSourcesAutomatically, AppSettings.options.linksSourcesAutomatically) { on -> AppSettings.update { it.copy(linksSourcesAutomatically = on) } } }
                }
                // Both are for the series of the library.
                if (place == app.defaultBackend && !known.isNullOrEmpty() && !app.library?.entries.isNullOrEmpty()) group(footer = T.sources.linksEverythingYouReadWith) {
                    row(hasTile = true) { LinkRow(T.finding.findSources, Tile.find) { perform.open(Place.Own { FindSourcesScreen(tracker) }) } }
                    row(hasTile = true) {
                        LinkRow(T.sources.moveSeries, Tile.move) { perform.open(Place.Own { MigrateSeriesScreen(targets, tracker) }) }
                    }
                }
                if (place == app.defaultBackend) group(T.sources.sourceUpdates) {
                    val options = AppSettings.options
                    row { SwitchRow(T.sources.lookForUpdatesDaily, options.checksExtensionUpdates) { on -> AppSettings.update { it.copy(checksExtensionUpdates = on) } } }
                    row { SwitchRow(T.sources.installThemAutomatically, options.updatesExtensionsAutomatically, options.checksExtensionUpdates) { on -> AppSettings.update { it.copy(updatesExtensionsAutomatically = on) } } }
                }
            }
            if (place == SourceBackend.DEVICE) group(footer = T.sources.encryptedLookupText) {
                row { ChoiceRow(T.sources.encryptedLookup, AppSettings.options.dnsProvider, DnsProvider.entries.map { it to Texts.observed(it.label()) }) { new -> AppSettings.update { it.copy(dnsProvider = new) } } }
            }
            if (place == SourceBackend.DEVICE) group(T.files.yourOwn, T.files.yourOwnText) {
                val own = app.files.all
                row(hasTile = true) { LinkRow(T.files.files, Tile.files, detail = if (own.isEmpty()) null else T.counts.series(own.size)) { perform.open(Place.Own { LocalFilesScreen() }) } }
                app.servers.forEach { row(hasTile = true) { LinkRow(it.name, it.kind.tile) { perform.open(Place.Own { SourcesScreen(it.id) }) } } }
                row(hasTile = true) { LinkRow(T.servers.addServer, Tile.add) { perform.open(Place.Own { ServerScreen() }) } }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

private fun LazyListScope.sources(place: SourceBackend, sources: List<ReadingSource>?, failed: (CoreException?) -> Unit) {
    if (sources == null) return item { Spinner() }
    if (sources.isEmpty()) return
    val shown = sources.filter { SourceLanguages.shows(it.language) }
    group(T.sources.sources) {
        shown.pinnedFirst().forEach { source -> row { SourceRow(source, failed) } }
        row(hasTile = true) {
            val perform = LocalActionHandler.current
            val hidden = sources.size - shown.size
            LinkRow(T.sources.languages, Tile.languages, detail = if (hidden > 0) T.sources.hiddenCount(hidden) else null) {
                perform.open(Place.Own { LanguagesScreen(sources.map { it.language }.toSet() - "all") })
            }
        }
        row(hasTile = true) {
            val perform = LocalActionHandler.current
            LinkRow(T.health.testSources, Tile.test) { perform.open(Place.Own { SourceTestScreen(place) }) }
        }
        if (shown.any { it.id in AppSettings.options.pinnedSources }) row {
            SwitchRow(T.sources.searchOnlyPinned, AppSettings.options.searchesPinnedOnly) { on -> AppSettings.update { it.copy(searchesPinnedOnly = on) } }
        }
    }
}

@Composable
private fun SourceRow(source: ReadingSource, failed: (CoreException?) -> Unit) {
    val app = app
    val perform = LocalActionHandler.current
    val isPinned = source.id in AppSettings.options.pinnedSources
    val isOff = source.id in AppSettings.options.hiddenSources
    var isHeld by remember { mutableStateOf(false) }
    val open: () -> Unit = { perform.open(Place.Own { SourceSettingsScreen(source) }) }
    Box {
        FormRowLayout(onHold = { isHeld = true }, onClick = if (source.hasSettings) open else ({ isHeld = true })) {
            LabelValueLayout(Modifier.weight(1f), label = { SourceLabel(source, Modifier.faded(if (isOff) 0.45f else 1f)) }) { if (isOff) Text(T.sources.isOff, color = palette.muted) }
            if (isPinned) Symbol(R.drawable.ic_keep_fill, T.sources.pinned, size = 16.dp, tint = palette.muted)
            if (source.hasSettings) Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
        }
        MenuList(isHeld, { isHeld = false }) {
            Item(if (isPinned) T.sources.unpin else T.sources.pin, if (isPinned) R.drawable.ic_keep_off else R.drawable.ic_keep) { AppSettings.update { it.copy(pinnedSources = it.pinnedSources.toggled(source.id)) } }
            Item(if (isOff) T.sources.turnOn else T.sources.turnOff, if (isOff) R.drawable.ic_visibility else R.drawable.ic_visibility_off) { AppSettings.update { it.copy(hiddenSources = it.hiddenSources.toggled(source.id)) } }
            if (source.backend == SourceBackend.DEVICE) Item(T.reader.openWebsite, R.drawable.ic_language) {
                app.scope.launch { failed(failure { app.runInBackground { sourceWebsite(source.backend, source.id) }?.let { SourceWebsite.visibleUrl = it } }) }
            }
        }
    }
}

/** The picture of something that comes from elsewhere. */
@Composable
fun Logo(url: String?, size: Dp) = RemoteImage(url, Modifier.size(size).clip(RoundedCornerShape(size * 0.24f)))

@Composable
fun SourceLabel(source: ReadingSource, modifier: Modifier = Modifier) = Row(modifier, Arrangement.spacedBy(Sizes.margin), Alignment.CenterVertically) {
    if (source.backend == SourceBackend.LOCAL_FILES) TileView(Tile.files, Modifier) else Logo(source.icon, Sizes.tile)
    val language = SourceLanguages.name(source.language)
    RowTitles(source.name, when (source.backend) {
        SourceBackend.DEVICE -> language
        SourceBackend.SERVER -> T.sources.onServer(language)
        SourceBackend.LOCAL_FILES -> T.servers.onThisDevice
        SourceBackend.MEDIA_SERVER -> T.servers.onYourServer
    })
}
