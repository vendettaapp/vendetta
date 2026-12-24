package party.cleo.vendetta.series

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.host
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.SourceManga
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.library.place
import party.cleo.vendetta.reader.name
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.sources.ExtensionsScreen
import party.cleo.vendetta.sources.SiteCheck
import party.cleo.vendetta.sources.SourceLabel
import party.cleo.vendetta.sources.SourceLanguages
import party.cleo.vendetta.sources.SourcesScreen
import party.cleo.vendetta.sources.connectServer
import party.cleo.vendetta.sources.pinnedFirst

private class LinkModel(info: SeriesInfo, private val app: AppModel) {
    private val own = listOf(info.title) + info.altTitles
    var sources by mutableStateOf<List<ReadingSource>?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var query by mutableStateOf("")
    /** What the sources are asked for: the series' own titles until something else is submitted. */
    var titles by mutableStateOf(own)
        private set
    private val matches = mutableMapOf<ReadingSource, SourceMatches>()

    fun type(text: String) {
        query = text
        if (text.isEmpty()) titles = own
    }
    fun submit() { if (query.isNotBlank()) titles = listOf(query.trim()) }
    fun matches(source: ReadingSource) = matches.getOrPut(source) { SourceMatches(source, app) }

    suspend fun load() {
        error = null
        val found = mutableListOf<ReadingSource>()
        val places = listOfNotNull(SourcePlace.DEVICE.takeIf { app.defaultPlace == it }, SourcePlace.SERVER.takeIf { app.sourceServer != null })
        for (place in places) failure { found += app.ask { readingSources(place) } }?.let { error = it }
        if (found.isNotEmpty() || error == null) sources = found
    }
}

/** One source's best guesses. */
private class SourceMatches(val source: ReadingSource, private val app: AppModel) {
    var found by mutableStateOf<List<SourceManga>?>(null)
        private set
    private var searched by mutableStateOf<List<String>?>(null)
    var error by mutableStateOf<CoreException?>(null)
        private set

    fun isFor(titles: List<String>) = searched == titles

    suspend fun search(titles: List<String>) {
        if (searched == titles) return
        error = null
        error = failure {
            found = app.ask { suggestSourceManga(source.place, source.id, titles) }.distinctBy { it.id }
            searched = titles
        }
    }
}

/** Finds a series in the reading sources, and links the one the reader picks. */
// parity: series.link
@Composable
fun LinkSourceScreen(info: SeriesInfo, linked: (SourceLink) -> Unit) {
    val app = app
    val back = LocalBack.current
    val perform = LocalPerform.current
    val model = kept("link") { LinkModel(info, app) }
    // Also after coming back, when extensions may have changed.
    LaunchedEffect(app.sourceServer) { model.load() }
    val needsServer = app.defaultPlace == SourcePlace.SERVER && app.sourceServer == null
    Screen(
        T.linking.linkSource,
        actions = { IconAction(T.linking.readingSources, R.drawable.ic_extension) { perform.open(Place.Own { SourcesScreen(app.defaultPlace) }) } },
        below = { if (!needsServer) SearchField(model.query, model::type, info.title, onSubmit = model::submit) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(24.dp)) {
            if (needsServer) return@LazyColumn connectServer()
            val sources = model.sources
            val error = model.error
            if (sources == null) return@LazyColumn item { if (error == null) Spinner() else ErrorView(error, retry = model::load) }
            val shown = sources.filter { SourceLanguages.shows(it.language) && it.id !in AppSettings.options.hiddenSources }.pinnedFirst()
            item { Text(T.linking.pickTheSameSeriesIts, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline, color = palette.muted) }
            items(shown, { "${it.place} ${it.id}" }) { source ->
                MatchesView(model.matches(source), model.titles) { manga ->
                    linked(SourceLink(source.place, source.id, source.name, manga.id, manga.title, manga.cover, manga.detail))
                    back()
                }
            }
            if (error != null) item { Text(T.linking.noAnswer(error.detail), Modifier.padding(horizontal = Sizes.margin), style = Fonts.footnote, color = palette.muted) }
            if (shown.isEmpty()) item {
                EmptyView(T.linking.noSources, R.drawable.ic_extension, T.linking.getSomeToReadHere) {
                    Pill(T.linking.getSources) { perform.open(Place.Own { ExtensionsScreen(app.defaultPlace) }) }
                }
            }
        }
    }
}

@Composable
private fun MatchesView(model: SourceMatches, titles: List<String>, pick: (SourceManga) -> Unit) {
    val app = app
    LaunchedEffect(titles) { app.scope.launch { model.search(titles) } }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SourceLabel(model.source, Modifier.padding(horizontal = Sizes.margin))
        val found = model.found.takeIf { model.isFor(titles) }
        val error = model.error
        when {
            found?.isEmpty() == true -> Text(T.linking.nothingFound, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline, color = palette.muted)
            found != null -> LazyRow(contentPadding = PaddingValues(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(found.take(20), { it.id }) { manga ->
                    Column(Modifier.width(100.dp).pressable { pick(manga) }, Arrangement.spacedBy(6.dp)) {
                        Cover(manga.cover, 100.dp)
                        Text(manga.title, style = Fonts.caption, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            error != null -> Row(Modifier.fillMaxWidth().padding(start = Sizes.margin), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Text(error.detail, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
                BarButton(if (error.check == null) T.common.tryAgain else T.common.openCheck) {
                    SiteCheck.allow(error.check?.host())
                    app.scope.launch { model.search(titles) }
                }
            }
            else -> Spinner(Modifier.height(170.dp))
        }
    }
}
