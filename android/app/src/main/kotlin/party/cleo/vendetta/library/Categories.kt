package party.cleo.vendetta.library

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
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
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.rememberFromCore
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.CategoryRule
import party.cleo.vendetta.core.SeriesCategory
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings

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
                                tint = if (count == 0) palette.muted.faded(0.5f) else palette.primary,
                            )
                        }
                    }
                }
                row { ButtonRow(T.categories.newCategory, R.drawable.ic_add) { isNaming = true } }
            }
        }
        if (isNaming) {
            TextPromptDialog(T.categories.newCategory2, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) {
                library.addCategory(it.trim())
                library.setCategoryMembership(series, it.trim(), true)
            }
        }
    }
}

/** Adds, renames, sorts and removes categories, and chooses which shelves the library shows. */
// parity: library.categories, library.shelf-choice
@Composable
fun CategoriesScreen(library: LibraryModel) {
    var isNaming by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val names = library.categories.map { it.name }
    /** A locked one asks first. */
    fun change(category: SeriesCategory, work: () -> Unit) { scope.launch { if (category.rule != CategoryRule.LOCKED || AppLock.authenticate(T.lock.changeCategory(category.name))) work() } }
    fun move(from: Int, to: Int) = library.reorderCategories(names.toMutableList().apply { add(to, removeAt(from)) })
    val shelves = rememberFromCore(library.revision, AppSettings.revision) { shelfSettings(library.tracker) }.orEmpty()
    val app = app
    Screen(T.categories.categoriesAndShelves) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(T.categories.categories, footer = T.categories.categoriesStayOnThisDevice + "\n\n" + T.categories.rulesText) {
                library.categories.forEachIndexed { index, category ->
                    row {
                        Menu({
                            Item(T.android.rename, R.drawable.ic_edit) { renaming = category.name }
                            // parity: library.hidden-categories
                            Submenu(T.categories.showSeries, R.drawable.ic_visibility, Texts.observed(category.rule.label())) {
                                Choices(CategoryRule.entries.map { it to Texts.observed(it.label()) }, category.rule) { rule -> change(category) { library.setRule(category.name, rule) } }
                            }
                            Item(T.android.moveUp, R.drawable.ic_arrow_upward, enabled = index > 0) { move(index, index - 1) }
                            Item(T.android.moveDown, R.drawable.ic_arrow_downward, enabled = index < names.lastIndex) { move(index, index + 1) }
                            Item(T.common.remove, R.drawable.ic_delete, destructive = true) { change(category) { library.removeCategory(category.name) } }
                        }) { open ->
                            FormRowLayout(onClick = open) {
                                Text(category.name, Modifier.weight(1f))
                                category.rule.symbol?.let { Symbol(it, Texts.observed(category.rule.label()), size = 18.dp, tint = palette.muted) }
                                Text("${category.series.size}", color = palette.muted)
                                Symbol(R.drawable.ic_more_vert, size = 20.dp, tint = palette.muted)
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
        }
    }
    if (isNaming) TextPromptDialog(T.categories.newCategory2, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) { library.addCategory(it.trim()) }
    renaming?.let { old ->
        TextPromptDialog(T.categories.renameCategory, button = T.common.save, initial = old, placeholder = T.categories.name, onClosed = { renaming = null }) { library.renameCategory(old, it.trim()) }
    }
}

private val CategoryRule.symbol get() = when (this) {
    CategoryRule.SHOWN -> null
    CategoryRule.HIDDEN -> R.drawable.ic_visibility_off
    CategoryRule.LOCKED -> R.drawable.ic_lock_fill
}
