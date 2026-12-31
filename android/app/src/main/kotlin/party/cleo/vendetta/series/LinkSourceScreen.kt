package party.cleo.vendetta.series

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.short
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.SourceManga
import party.cleo.vendetta.core.SourceSummary
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.sources.ExtensionsScreen
import party.cleo.vendetta.sources.SiteCheck
import party.cleo.vendetta.sources.SourceLabel
import party.cleo.vendetta.sources.SourceLanguages
import party.cleo.vendetta.sources.SourcesScreen
import party.cleo.vendetta.sources.pinnedFirst

private class LinkSourceModel(private val tracker: String, private val series: String, private val seriesTitles: List<String>, private val app: AppModel) {
    var sources by mutableStateOf<List<ReadingSource>?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var query by mutableStateOf("")
    /** What the sources are asked for: the series' own titles until something else is submitted. */
    var titles by mutableStateOf(seriesTitles)
        private set
    private val matches = mutableMapOf<ReadingSource, SourceSearchResults>()

    fun updateQuery(text: String) {
        query = text
        if (text.isEmpty()) titles = seriesTitles
    }
    fun submit() { if (query.isNotBlank()) titles = listOf(query.trim()) }
    fun matches(source: ReadingSource) = matches.getOrPut(source) { SourceSearchResults(source, tracker, series, app) }

    suspend fun load() {
        error = null
        val found = mutableListOf<ReadingSource>()
        for (place in app.core.logErrors { sourceBackends() }.orEmpty()) failure { found += app.runInBackground { readingSources(place) } }?.let { error = it }
        if (found.isNotEmpty() || error == null) sources = found
    }
}

private fun ReadingSource.link(manga: SourceManga) = SourceLink(backend, id, name, manga.id, manga.title, manga.cover, manga.detail)

/** One source's best guesses. */
private class SourceSearchResults(val source: ReadingSource, private val tracker: String, private val series: String, private val app: AppModel) {
    /** What the source has of its best guess. */
    var summary by mutableStateOf<SourceSummary?>(null)
        private set
    var results by mutableStateOf<List<SourceManga>?>(null)
        private set
    private var searchedTitles by mutableStateOf<List<String>?>(null)
    var error by mutableStateOf<CoreException?>(null)
        private set

    fun hasSearched(titles: List<String>) = searchedTitles == titles

    suspend fun search(titles: List<String>) {
        if (searchedTitles == titles) return
        error = null
        error = failure {
            results = app.runInBackground { suggestSourceManga(source.backend, source.id, titles) }.distinctBy { it.id }
            searchedTitles = titles
            summary = null
        }
        val best = results?.firstOrNull() ?: return
        failure { summary = app.runInBackground { fetchSourceSummary(tracker, series, source.link(best)) } }
    }
}

/** Finds a series in the reading sources, and links the one the user picks. */
// parity: series.link
@Composable
fun LinkSourceScreen(tracker: String, series: String, titles: List<String>, linked: (SourceLink) -> Unit) {
    val app = app
    val back = LocalBack.current
    val perform = LocalActionHandler.current
    val model = kept("link") { LinkSourceModel(tracker, series, titles, app) }
    // Also after coming back, when extensions may have changed.
    LaunchedEffect(app.servers) { model.load() }
    // Those that are there can be turned off, or be in other languages.
    val shown = model.sources?.filter { SourceLanguages.shows(it.language) && it.id !in AppSettings.options.hiddenSources }?.pinnedFirst()
    Screen(
        T.linking.linkSource,
        actions = { BarIconButton(T.linking.readingSources, R.drawable.ic_extension) { perform.open(Place.Own { SourcesScreen() }) } },
        below = if (shown?.isEmpty() == true) null else ({ SearchField(model.query, model::updateQuery, titles.first(), onSubmit = model::submit) }),
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(24.dp)) {
            val error = model.error
            if (shown == null) return@LazyColumn item { if (error == null) Spinner() else ErrorView(error, retry = model::load) }
            if (shown.isEmpty()) return@LazyColumn item {
                val areHidden = !model.sources.isNullOrEmpty()
                EmptyView(
                    if (areHidden) T.everything.allSourcesAreHidden else T.linking.noSources, R.drawable.ic_extension,
                    if (areHidden) T.everything.sourcesAreNotSelected else T.linking.getSomeToReadHere, Modifier.padding(top = 60.dp),
                ) {
                    Pill(if (areHidden) T.linking.readingSources else T.linking.getSources, Modifier.padding(top = 4.dp)) {
                        perform.open(Place.Own { if (app.canRunExtensions && !areHidden) ExtensionsScreen(SourceBackend.DEVICE) else SourcesScreen() })
                    }
                }
            }
            item { Text(T.linking.pickTheSameSeriesIts, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline, color = palette.muted) }
            items(shown, { "${it.backend} ${it.id}" }) { source ->
                MatchesView(model.matches(source), model.titles) { manga ->
                    linked(source.link(manga))
                    back()
                }
            }
            if (error != null) item { Text(T.linking.noAnswer(error.short), Modifier.padding(horizontal = Sizes.margin), style = Fonts.footnote, color = palette.muted) }
        }
    }
}

@Composable
private fun MatchesView(model: SourceSearchResults, titles: List<String>, pick: (SourceManga) -> Unit) {
    val app = app
    LaunchedEffect(titles) { app.scope.launch { model.search(titles) } }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        SourceLabel(model.source, Modifier.padding(horizontal = Sizes.margin))
        val found = model.results.takeIf { model.hasSearched(titles) }
        val error = model.error
        when {
            found?.isEmpty() == true -> Text(T.linking.nothingFound, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline, color = palette.muted)
            found != null -> LazyRow(contentPadding = PaddingValues(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(found.take(20), { it.id }) { manga ->
                    Column(Modifier.width(100.dp).pressable { pick(manga) }, Arrangement.spacedBy(6.dp)) {
                        Cover(manga.cover, 100.dp)
                        Text(manga.title, style = Fonts.caption, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        // parity: series.source-facts
                        model.summary?.takeIf { manga == found.first() }?.let { Text(it.text, style = Fonts.caption2, color = if (it.isMissingChapters) palette.destructive else palette.muted, maxLines = 3) }
                    }
                }
            }
            error != null -> LabelValueLayout(Modifier.fillMaxWidth().padding(start = Sizes.margin), label = {
                Text(error.short, style = Fonts.footnote, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }) {
                BarTextButton(if (error.check == null) T.common.tryAgain else T.common.openCheck) {
                    app.scope.launch {
                        SiteCheck.open(error.check)
                        model.search(titles)
                    }
                }
            }
            else -> Spinner(Modifier.height(170.dp))
        }
    }
}
