package party.cleo.vendetta.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.ReaderScope

/** Changes of the reader's settings, which nothing outside the reader has to be drawn again for. */
object ReaderSettings {
    /** Goes up with every change that `AppSettings.revision` doesn't count. */
    var revision by mutableIntStateOf(0)
        private set
    /** The newest value of each setting that isn't saved yet. */
    private val unsaved = mutableMapOf<String, Pair<ReaderScope, FormValue>>()
    private var isSaving = false

    fun reload() { revision += 1 }

    /** For a slider, which has new values faster than they can be saved: this neither waits for the core nor saves the ones in between. */
    fun slide(app: AppModel, scope: ReaderScope, id: String, value: FormValue, onError: (CoreException) -> Unit) {
        unsaved[id] = scope to value
        if (isSaving) return
        isSaving = true
        app.scope.launch {
            while (unsaved.isNotEmpty()) {
                val id = unsaved.keys.first()
                val (scope, value) = unsaved.remove(id) ?: continue
                try { app.runInBackground { changeReader(scope, id, value) } } catch (e: CoreException) { onError(e) }
                reload()
            }
            isSaving = false
        }
    }
}
