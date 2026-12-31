package party.cleo.vendetta.library

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.rememberFromCore
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.CategoryRule
import party.cleo.vendetta.core.SeriesCategory
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.TextRow
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.FormKind
import party.cleo.vendetta.settings.FormScreen

/** Puts series into categories. */
// parity: series.categories
@Composable
fun CategoryPicker(library: LibraryModel, series: List<String>, onClosed: () -> Unit) {
    var isNaming by remember { mutableStateOf(false) }
    Sheet(onClosed) { close ->
        SheetBar(if (series.size == 1) T.categories.categories else T.categories.ofSeries(series.size), trailing = { BarTextButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                library.categories.forEach { category ->
                    row {
                        val count = series.count { it in category.series }
                        FormRowLayout(
                            Modifier.semantics { stateDescription = if (count == 0) T.categories.notInIt else if (count == series.size) T.categories.inIt else T.categories.someAreInIt },
                            onClick = { library.setCategoryMembership(series, category.name, count < series.size) },
                        ) {
                            Text(category.name, Modifier.weight(1f))
                            Symbol(
                                if (count == 0) R.drawable.ic_circle else if (count == series.size) R.drawable.ic_check_circle_fill else R.drawable.ic_do_not_disturb_on_fill,
                                tint = if (count == 0) palette.muted.faded(0.5f) else palette.mark,
                            )
                        }
                    }
                }
                row { ButtonRow(T.categories.newCategory, R.drawable.ic_add) { isNaming = true } }
            }
        }
        if (isNaming) {
            TextPromptDialog(T.categories.newCategory2, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) {
                val name = it.trim()
                // If there is one with this name, it is the one that was meant.
                if (library.categories.none { category -> category.name == name }) library.addCategory(name)
                library.setCategoryMembership(series, name, true)
            }
        }
    }
}

/** Adds, renames, sorts and removes categories, and chooses which shelves the library shows. */
// parity: library.categories, library.shelf-choice
@Composable
fun CategoriesScreen(library: LibraryModel) {
    var isNaming by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val names = library.categories.map { it.name }
    fun move(from: Int, to: Int) = library.reorderCategories(names.toMutableList().apply { add(to, removeAt(from)) })
    val shelves = rememberFromCore(library.revision, AppSettings.revision) { shelfSettings(library.tracker) }.orEmpty()
    val readyShelves = rememberFromCore(library.revision, AppSettings.revision) { readyLibraryShelves(library.tracker) }.orEmpty()
    val app = app
    val perform = LocalActionHandler.current
    Screen(T.categories.categoriesAndShelves) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(T.categories.categories, footer = T.categories.categoriesStayOnThisDevice) {
                library.categories.forEachIndexed { index, category ->
                    row {
                        FormRowLayout(onClick = { perform.open(Place.Own { CategoryScreen(library, category.name) }) }) {
                            Text(category.name, Modifier.weight(1f))
                            category.rule.symbol?.let { Symbol(it, Texts.observed(category.rule.label()), size = 18.dp, tint = palette.muted) }
                            Text("${category.series.size}", color = palette.muted)
                            BarMenuButton(T.common.more, R.drawable.ic_more_vert) {
                                Item(T.android.moveUp, R.drawable.ic_arrow_upward, enabled = index > 0) { move(index, index - 1) }
                                Item(T.android.moveDown, R.drawable.ic_arrow_downward, enabled = index < names.lastIndex) { move(index, index + 1) }
                                Item(T.common.remove, R.drawable.ic_delete, destructive = true) { scope.launch { if (category.authenticateIfLocked()) library.removeCategory(category.name) } }
                            }
                        }
                    }
                }
                row { ButtonRow(T.categories.newCategory, R.drawable.ic_add) { isNaming = true } }
            }
            if (shelves.isNotEmpty()) group(T.categories.shownShelves, footer = T.categories.shownShelvesText) {
                shelves.forEach { one ->
                    row {
                        SwitchRow(one.title, one.isVisible) { isVisible ->
                            app.core.showErrors { setShelfVisible(library.tracker, one.shelf, isVisible) }
                            AppSettings.reload()
                        }
                    }
                }
            }
            // parity: library.ready-shelves
            if (readyShelves.isNotEmpty()) group(T.categories.readyShelves, footer = T.categories.readyShelvesText) {
                readyShelves.forEach { name ->
                    row {
                        ButtonRow(name, R.drawable.ic_add) {
                            app.core.showErrors { addReadyLibraryShelf(library.tracker, name) }
                            AppSettings.reload()
                        }
                    }
                }
            }
        }
    }
    if (isNaming) TextPromptDialog(T.categories.newCategory2, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) { library.addCategory(it.trim()) }
}

/** The name of a category, where its series can be seen, and what happens with their new chapters. */
// parity: library.hidden-categories
@Composable
private fun CategoryScreen(library: LibraryModel, initialName: String) {
    var savedName by kept("saved name") { mutableStateOf(initialName) }
    var name by kept("name") { mutableStateOf(initialName) }
    val scope = rememberCoroutineScope()
    // Not with every letter.
    DisposableEffect(Unit) {
        onDispose {
            val (new, names) = name.trim() to library.categories.map { it.name }
            if (new.isNotEmpty() && savedName in names && new != savedName) {
                library.renameCategory(savedName, new)
                // The name may be taken, also by one that is written a bit differently.
                if (new !in names && library.categories.any { it.name == new }) savedName = new
            }
        }
    }
    val category = library.categories.firstOrNull { it.name == savedName } ?: return
    FormScreen(category.name, FormKind.Category(library.tracker, category.name), null, first = {
        group { row { TextRow(T.categories.name, name, T.categories.name) { name = it } } }
        group(footer = T.categories.rulesText) {
            row {
                ChoiceRow(T.categories.showSeries, category.rule, CategoryRule.entries.map { it to Texts.observed(it.label()) }) { rule ->
                    scope.launch {
                        if ((rule != CategoryRule.LOCKED || AppLock.canLock()) && category.authenticateIfLocked()) library.setRule(category.name, rule)
                    }
                }
            }
        }
    })
}

/** A locked one asks first. */
private suspend fun SeriesCategory.authenticateIfLocked() = rule != CategoryRule.LOCKED || AppLock.authenticate(T.lock.changeCategory(name))

private val CategoryRule.symbol get() = when (this) {
    CategoryRule.SHOWN -> null
    CategoryRule.HIDDEN -> R.drawable.ic_visibility_off
    CategoryRule.LOCKED -> R.drawable.ic_lock_fill
}
