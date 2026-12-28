package party.cleo.vendetta.series

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.GroupChoice
import party.cleo.vendetta.core.GroupRule
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** The groups that are preferred or hidden for every series. */
// parity: chapters.groups
@Composable
fun GroupsScreen(tracker: Tracker) {
    val core = app.core
    fun known() = core.logErrors { groupRules(tracker.id, null) }.orEmpty()
    var rules by remember { mutableStateOf(known()) }
    var isNaming by remember { mutableStateOf(false) }
    fun set(choice: GroupChoice?, group: String) {
        core.showErrors { setGroupRule(tracker.id, null, group, choice) }
        rules = known()
    }
    Screen(T.chapterOptions.groups) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            // The core has the preferred ones first, in their order.
            val (preferred, others) = rules.partition { it.choice == GroupChoice.PREFER }
            // parity: chapters.group-order
            if (preferred.isNotEmpty()) group(T.chapterOptions.preferred, T.chapterOptions.preferredOrder) {
                row {
                    Arranged(preferred, { it.group }, { order ->
                        core.showErrors { reorderPreferredGroups(order.map { it.group }) }
                        rules = known()
                    }) { rule, handle ->
                        GroupLine(rule, ::set) { Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(rule.group), handle.padding(10.dp), 24.dp, palette.muted) }
                    }
                }
            }
            group(footer = T.chapterOptions.countsForEverySeriesA) {
                others.forEach { rule -> row { GroupLine(rule, ::set) } }
                row { ButtonRow(T.chapterOptions.addGroup, R.drawable.ic_add) { isNaming = true } }
            }
        }
    }
    if (isNaming) TextPromptDialog(T.chapterOptions.addGroup2, button = T.common.save, placeholder = T.categories.name, onClosed = { isNaming = false }) { set(GroupChoice.HIDE, it.trim()) }
}

@Composable
private fun GroupLine(rule: GroupRule, set: (GroupChoice?, String) -> Unit, handle: @Composable () -> Unit = {}) {
    val names = listOf(GroupChoice.PREFER to T.chapterOptions.preferred, GroupChoice.HIDE to T.chapterOptions.hidden)
    Menu({
        Choices(names, rule.choice) { set(it, rule.group) }
        Gap()
        Item(T.common.remove, R.drawable.ic_delete, destructive = true) { set(null, rule.group) }
    }) { open ->
        FormRowLayout(onClick = open) {
            Text(rule.group, Modifier.weight(1f))
            Text(names.firstOrNull { it.first == rule.choice }?.second.orEmpty(), color = palette.muted)
            Symbol(R.drawable.ic_unfold_more, size = 18.dp, tint = palette.muted)
            handle()
        }
    }
}
