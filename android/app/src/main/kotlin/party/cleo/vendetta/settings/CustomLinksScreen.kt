package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.CustomLink
import party.cleo.vendetta.core.parseCustomLink
import party.cleo.vendetta.core.replaceCustomLink
import party.cleo.vendetta.core.suggestedCustomLinks
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Links that stand on the page of every series. */
// parity: series.own-links
@Composable
fun CustomLinksScreen() {
    val links = AppSettings.options.customLinks
    val suggested = remember(links) { suggestedCustomLinks(links) }
    fun set(new: List<CustomLink>) = AppSettings.update { it.copy(customLinks = new) }
    var edited by remember { mutableStateOf<CustomLink?>(null) }
    var isAdding by remember { mutableStateOf(false) }
    Screen(T.settings.ownLinks) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.settings.ownLinksText) {
                if (links.isNotEmpty()) row {
                    Arranged(links, { it.name + it.urlTemplate }, ::set) { link, handle ->
                        FormRowLayout(onClick = { edited = link }) {
                            RowTitles(link.name, link.urlTemplate, Modifier.weight(1f))
                            Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(link.name), handle.padding(10.dp), 24.dp, palette.muted)
                        }
                    }
                }
                row { ButtonRow(T.ownLinks.add, R.drawable.ic_add) { isAdding = true } }
            }
            if (suggested.isNotEmpty()) group(T.ownLinks.suggestions) {
                suggested.forEach { link -> row { ButtonRow(link.name, R.drawable.ic_add) { set(links + link) } } }
            }
        }
    }
    if (isAdding) LinkEditor(null, { set(replaceCustomLink(links, null, it)) }, {}) { isAdding = false }
    edited?.let { old -> LinkEditor(old, { new -> set(replaceCustomLink(links, old, new)) }, { set(links - old) }) { edited = null } }
}

@Composable
private fun LinkEditor(link: CustomLink?, save: (CustomLink) -> Unit, remove: () -> Unit, onClosed: () -> Unit) {
    var name by remember { mutableStateOf(link?.name.orEmpty()) }
    var address by remember { mutableStateOf(link?.urlTemplate.orEmpty()) }
    val usable = remember(name, address) { parseCustomLink(name, address) }
    Sheet(onClosed) { close ->
        SheetBar(link?.name ?: T.ownLinks.add, { BarTextButton(T.common.cancel, onClick = close) }, {
            BarTextButton(T.common.save, usable != null) {
                usable?.let(save)
                close()
            }
        })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group(footer = T.ownLinks.how("{title}")) {
                row { FormRowLayout { Field(name, { name = it }, T.categories.name, Modifier.weight(1f)) } }
                row { FormRowLayout { Field(address, { address = it }, T.ownLinks.address, Modifier.weight(1f), keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri)) } }
            }
            if (link != null) group {
                row {
                    ButtonRow(T.common.remove, destructive = true) {
                        remove()
                        close()
                    }
                }
            }
        }
    }
}
