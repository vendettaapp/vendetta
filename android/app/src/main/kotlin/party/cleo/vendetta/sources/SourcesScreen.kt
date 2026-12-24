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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.core.SourceProblem
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.Titles
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.series.MoveSeriesScreen
import party.cleo.vendetta.settings.AppSettings

fun List<ReadingSource>.pinnedFirst() = partition { it.id in AppSettings.options.pinnedSources }.let { (pinned, others) -> pinned + others }
private fun List<String>.toggled(value: String) = if (value in this) this - value else this + value

/** What there is to read from. Extensions run on this device; a server that runs them is an extra. */
// parity: sources.list, sources.tracker
@Composable
fun SourcesScreen(place: SourcePlace) {
    val app = app
    val perform = LocalPerform.current
    val server = app.sourceServer
    val isReady = place == SourcePlace.DEVICE || server != null
    var sources by kept("sources") { mutableStateOf<List<ReadingSource>?>(null) }
    var problems by kept("problems") { mutableStateOf(emptyList<SourceProblem>()) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val load: suspend () -> Unit = {
        if (isReady) failure {
            sources = app.ask { readingSources(place) }
            problems = app.ask { sourceProblems(place) }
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
    Screen(if (place == SourcePlace.DEVICE) T.sources.readingSources else T.sources.suwayomiServer, refresh = load) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            if (place == SourcePlace.SERVER) {
                if (server == null) connectServer() else connected(server) { error = it }
            }
            if (isReady) {
                group(footer = if (sources?.isEmpty() == true) T.sources.addARepositoryThenGet else null) {
                    val updates = app.extensionUpdates.takeIf { place == app.defaultPlace && it > 0 }
                    row(hasTile = true) { LinkRow(T.sources.getSources, Tile.extensions, detail = updates?.toString()) { perform.open(Place.Own { ExtensionsScreen(place) }) } }
                    row(hasTile = true) { LinkRow(T.sources.sourceRepositories, Tile.repositories) { perform.open(Place.Own { ExtensionRepositoriesScreen(place) }) } }
                }
                sourceProblems(place, problems, load)
                sources(sources)
                val known = sources
                val tracker = app.tracker
                if (place == app.defaultPlace && !known.isNullOrEmpty()) group(footer = T.sources.linksEverythingYouReadWith) {
                    row(hasTile = true) {
                        LinkRow(T.sources.moveSeries, Tile.move) { perform.open(Place.Own { MoveSeriesScreen(known.filter { SourceLanguages.shows(it.language) }.pinnedFirst(), tracker) }) }
                    }
                }
                if (place == app.defaultPlace) group(T.sources.sourceUpdates) {
                    val options = AppSettings.options
                    row { SwitchRow(T.sources.lookForUpdatesDaily, options.checksExtensions) { on -> AppSettings.change { it.copy(checksExtensions = on) } } }
                    row { SwitchRow(T.sources.installThemAutomatically, options.updatesExtensions, options.checksExtensions) { on -> AppSettings.change { it.copy(updatesExtensions = on) } } }
                }
            }
            if (place == SourcePlace.DEVICE) group(footer = T.sources.optionalIfYouAlreadyHave) {
                row { LinkRow(T.sources.suwayomiServer, Tile.server, detail = if (server == null) T.common.off else T.common.on) { perform.open(Place.Own { SourcesScreen(SourcePlace.SERVER) }) } }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

private fun LazyListScope.sources(sources: List<ReadingSource>?) {
    if (sources == null) return item { Spinner() }
    if (sources.isEmpty()) return
    val shown = sources.filter { SourceLanguages.shows(it.language) }
    group(T.sources.sources) {
        shown.pinnedFirst().forEach { source -> row { SourceRow(source) } }
        row(hasTile = true) {
            val perform = LocalPerform.current
            val hidden = sources.size - shown.size
            LinkRow(T.sources.languages, Tile.languages, detail = if (hidden > 0) T.sources.hiddenCount(hidden) else null) {
                perform.open(Place.Own { LanguagesScreen(sources.map { it.language }.toSet() - "all") })
            }
        }
    }
}

@Composable
private fun SourceRow(source: ReadingSource) {
    val perform = LocalPerform.current
    val isPinned = source.id in AppSettings.options.pinnedSources
    val isOff = source.id in AppSettings.options.hiddenSources
    var isHeld by remember { mutableStateOf(false) }
    val open: () -> Unit = { perform.open(Place.Own { SourceSettingsScreen(source) }) }
    Box {
        FormLine(onHold = { isHeld = true }, onClick = if (source.hasSettings) open else ({ isHeld = true })) {
            SourceLabel(source, Modifier.weight(1f).alpha(if (isOff) 0.45f else 1f))
            if (isPinned) Symbol(R.drawable.ic_keep_fill, T.sources.pinned, size = 16.dp, tint = palette.muted)
            if (isOff) Text(T.sources.isOff, color = palette.muted)
            if (source.hasSettings) Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
        }
        MenuList(isHeld, { isHeld = false }) {
            Item(if (isPinned) T.sources.unpin else T.sources.pin, if (isPinned) R.drawable.ic_keep_off else R.drawable.ic_keep) { AppSettings.change { it.copy(pinnedSources = it.pinnedSources.toggled(source.id)) } }
            Item(if (isOff) T.sources.turnOn else T.sources.turnOff, if (isOff) R.drawable.ic_visibility else R.drawable.ic_visibility_off) { AppSettings.change { it.copy(hiddenSources = it.hiddenSources.toggled(source.id)) } }
        }
    }
}

/** The picture of something that comes from elsewhere. */
@Composable
fun Logo(url: String?, size: Dp) = RemoteImage(url, Modifier.size(size).clip(RoundedCornerShape(size * 0.24f)))

@Composable
fun SourceLabel(source: ReadingSource, modifier: Modifier = Modifier) = Row(modifier, Arrangement.spacedBy(Sizes.margin), Alignment.CenterVertically) {
    Logo(source.icon, Sizes.tile)
    Titles(source.name, SourceLanguages.name(source.language).let { if (source.place == SourcePlace.SERVER) T.sources.onServer(it) else it })
}
