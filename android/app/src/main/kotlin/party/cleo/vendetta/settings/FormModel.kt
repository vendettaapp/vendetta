package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormSection
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.Tracker

/** Settings as the core describes them, so that both platforms have the same ones in the same order. */
// parity: settings.general, settings.appearance, settings.library
sealed interface FormKind {
    data class Page(val page: SettingsPage, /** Whose settings they are, unless it is the one in use. */ val tracker: String? = null) : FormKind
    /** All series without one. `usual` is what Automatic stands for. */
    data class Reader(val series: String?, val usual: ReaderMode) : FormKind
}

class FormModel(private val kind: FormKind, private val app: AppModel) {
    var error by mutableStateOf<CoreException?>(null)

    val tracker get() = (kind as? FormKind.Page)?.tracker?.let { id -> app.trackers.firstOrNull { it.id == id } } ?: app.tracker

    /** The form comes from the core, which can't say when it changes. */
    private data class State(val tracker: Tracker, val settings: Int, val library: Int?)
    private var known: Pair<State, List<FormSection>>? = null
    val sections: List<FormSection>
        get() {
            val state = State(tracker, AppSettings.changes, app.library(tracker)?.changes)
            known?.let { (at, sections) -> if (at == state) return sections }
            return app.core.attempt {
                when (kind) {
                    is FormKind.Page -> settingsForm(kind.page, tracker.id, AppLock.method)
                    is FormKind.Reader -> readerForm(kind.series, kind.usual)
                }
            }.orEmpty().also { known = state to it }
        }

    /** Where a row is in the list that `form` makes: every group has a title and may have a footer. */
    fun position(row: String): Int {
        var position = 0
        for (section in sections) {
            val index = section.rows.indexOfFirst { it.id == row }
            if (index >= 0) return position + 1 + index
            position += 1 + section.rows.size + if (section.footer == null) 0 else 1
        }
        return 0
    }

    fun change(id: String, value: FormValue) {
        val isOn = value == FormValue.On(true)
        when {
            kind is FormKind.Page && id == "notifiesChapters" && isOn -> app.scope.launch {
                error = failure {
                    Notifications.ask()
                    apply(id, value)
                }
            }
            // Turning it off is what somebody else would try.
            kind is FormKind.Page && id == "locks" -> app.scope.launch { if (AppLock.ask(if (isOn) T.settings.turnOnTheLock else T.settings.turnOffTheLock)) apply(id, value) }
            else -> apply(id, value)
        }
    }

    private fun apply(id: String, value: FormValue) {
        try {
            when (kind) {
                is FormKind.Page -> app.changed(app.core.changeSetting(id, value, tracker.id))
                is FormKind.Reader -> app.core.changeReader(kind.series, id, value)
            }
        } catch (e: CoreException) { error = e }
        AppSettings.reload()
    }
}

@Composable
fun rememberForm(kind: FormKind): FormModel {
    val app = app
    return remember(kind) { FormModel(kind, app) }
}
