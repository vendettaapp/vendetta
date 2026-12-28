package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.plus
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.EditableSection
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Section
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.MenuScope

/** The page that a section stands on, for changing it from there. */
class PageEditing(val tracker: Tracker, val ref: PageRef, val open: () -> Unit, val edit: (EditableSection) -> Unit)

/** Null where pages can't be changed. */
val LocalPageEditing = staticCompositionLocalOf<PageEditing?> { null }

/** What holding a heading offers. */
@Composable
fun MenuScope.SectionMenu(section: Section, page: PageEditing) {
    val app = app
    val parts = remember(app.pageRevision) { app.editableSections(page.tracker, page.ref) }
    fun change(work: Vendetta.() -> Unit) {
        app.core.showErrors(work)
        app.pageChanged()
    }
    parts.firstOrNull { it.id == section.id }?.let { part -> Item(T.pageEditor.editSection, R.drawable.ic_edit) { page.edit(part) } }
    Item(T.pageEditor.removeFromPage, R.drawable.ic_do_not_disturb_on) {
        change { setVisibleSections(page.tracker.id, page.ref, parts.filter { it.isVisible && it.id != section.id }.map { it.id }) }
    }
    Item(T.pageEditor.editPage, R.drawable.ic_tune, onClick = page.open)
}
