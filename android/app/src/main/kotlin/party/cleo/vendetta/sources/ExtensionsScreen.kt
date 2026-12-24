package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Extension
import party.cleo.vendetta.core.ExtensionChange
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.GroupTitle
import party.cleo.vendetta.design.Line
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings

// parity: sources.extensions
private class ExtensionsModel(val place: SourcePlace, private val app: AppModel) {
    var extensions by mutableStateOf<List<Extension>?>(null)
        private set
    val busy = mutableStateSetOf<String>()
    var query by mutableStateOf("")
    /** Why there is no list. */
    var problem by mutableStateOf<CoreException?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)

    suspend fun load(refresh: Boolean) {
        problem = null
        val failed = failure {
            val known = app.ask { extensions(place, refresh) }
            extensions = if (known.isEmpty() && !refresh && place == SourcePlace.SERVER) app.ask { extensions(place, true) } else known
            app.found(extensions.orEmpty(), place)
        } ?: return
        // One repository that doesn't answer leaves the others.
        if (refresh) failure { extensions = app.ask { extensions(place, false) } }
        if (extensions == null) problem = failed else error = failed
    }

    fun change(extension: Extension, change: ExtensionChange) {
        busy += extension.id
        app.scope.launch {
            failure { app.ask { changeExtension(place, extension.id, change) } }?.let { error = it }
            load(refresh = false)
            busy -= extension.id
        }
    }
}

@Composable
fun ExtensionsScreen(place: SourcePlace) {
    val app = app
    val perform = LocalPerform.current
    val model = kept("extensions") { ExtensionsModel(place, app) }
    var removing by remember { mutableStateOf<Extension?>(null) }
    // Coming back from the repositories can bring new ones.
    LaunchedEffect(Unit) { model.load(refresh = false) }
    Screen(T.sources.getSources, below = { SearchField(model.query, { model.query = it }, T.sources.searchSources) }, refresh = { model.load(refresh = true) }) { padding ->
        val all = model.extensions
        val problem = model.problem
        val showsMature = remember(AppSettings.changes) { app.core.quietly { matureContent() } == true }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            if (all == null) return@LazyColumn item { if (problem == null) Spinner() else ErrorView(problem, compact = true) { model.load(refresh = true) } }
            if (all.isEmpty()) return@LazyColumn group(footer = T.sources.vendettaComesWithoutAnySources) {
                row { LinkRow(T.sources.addASourceRepository) { perform.open(Place.Own { ExtensionRepositoriesScreen(place) }) } }
            }
            val found = all.filter { it.name.contains(model.query.trim(), ignoreCase = true) }
            val (installed, others) = found.partition { it.installed }
            val (updates, current) = installed.partition { it.hasUpdate }
            val offered = others.filter { !it.obsolete && SourceLanguages.shows(it.language) }
            // Servers also mark sites that have a little of it, so there it only gets a label.
            val available = offered.filter { place == SourcePlace.SERVER || !it.mature || showsMature }
            extensions(T.sources.updates, updates, model, { removing = it }) {
                if (updates.size > 1) BarButton(T.sources.updateAll) { updates.filter { it.id !in model.busy }.forEach { model.change(it, ExtensionChange.UPDATE) } }
            }
            extensions(T.sources.installed, current, model, { removing = it })
            extensions(T.sources.available, available, model, { removing = it })
            val hidden = offered.size - available.size
            if (hidden > 0) item {
                Text(
                    T.sources.adultsOnly(hidden),
                    Modifier.padding(horizontal = 32.dp, vertical = 16.dp), style = Fonts.footnote, color = palette.muted,
                )
            }
            if (installed.isEmpty() && offered.isEmpty()) item { NoResults(model.query) }
        }
    }
    removing?.let {
        Confirm(T.common.removeQuestion(it.name), T.sources.seriesLinkedToItCant, T.common.remove, onClosed = { removing = null }) { model.change(it, ExtensionChange.UNINSTALL) }
    }
    ErrorDialog(model.error) { model.error = null }
}

/** There can be more than a thousand, so each is a row of the list and not part of one card. */
private fun LazyListScope.extensions(title: String, all: List<Extension>, model: ExtensionsModel, remove: (Extension) -> Unit, action: @Composable () -> Unit = {}) {
    if (all.isEmpty()) return
    item {
        Row(verticalAlignment = Alignment.Bottom) {
            Box(Modifier.weight(1f)) { GroupTitle(title) }
            action()
        }
    }
    items(all, { "$title ${it.id}" }, { "extension" }) { extension ->
        ExtensionRow(extension, model, remove)
        Line(Modifier.padding(start = Sizes.margin + 50.dp))
    }
}

@Composable
private fun ExtensionRow(extension: Extension, model: ExtensionsModel, remove: (Extension) -> Unit) {
    var isHeld by remember { mutableStateOf(false) }
    Box {
        val hold: (() -> Unit)? = if (extension.installed) ({ isHeld = true }) else null
        FormLine(onHold = hold, onClick = hold) {
            Logo(extension.icon, 38.dp)
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Text(extension.name)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(SourceLanguages.name(extension.language), style = Fonts.caption, color = palette.muted)
                    Text(extension.version, style = Fonts.caption, color = palette.muted)
                    if (extension.mature) Text("18+", style = Fonts.caption, color = palette.destructive)
                    if (extension.obsolete) Text(T.sources.noLongerOffered, style = Fonts.caption, color = palette.star)
                }
            }
            val (label, change) = if (extension.hasUpdate) T.sources.update to ExtensionChange.UPDATE else T.sources.install to ExtensionChange.INSTALL
            if (extension.id in model.busy) CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
            else if (extension.hasUpdate || !extension.installed) Pill(label, Modifier.semantics { contentDescription = "$label ${extension.name}" }, height = 32.dp) { model.change(extension, change) }
        }
        MenuList(isHeld, { isHeld = false }) { Item(T.common.remove, R.drawable.ic_delete, destructive = true) { remove(extension) } }
    }
}
