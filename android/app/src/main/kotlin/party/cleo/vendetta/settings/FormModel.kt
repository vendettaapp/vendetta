package party.cleo.vendetta.settings

import android.os.Build
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormSection
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderScope
import party.cleo.vendetta.core.ReaderSettingsPage
import party.cleo.vendetta.core.SettingRequirement
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.settingRequirement
import party.cleo.vendetta.core.Tracker

/** Settings as the core describes them, so that both platforms have the same ones in the same order. */
// parity: settings.general, settings.appearance, settings.library, library.category-new-chapters
sealed interface FormKind {
    data class Page(val page: SettingsPage, /** Whose settings they are, unless it is the one in use. */ val tracker: String? = null) : FormKind
    /** `usual` is what Automatic stands for, and `reading` the series on the screen. */
    data class Reader(val scope: ReaderScope, val usual: ReaderMode, val part: ReaderSettingsPage, val reading: ReaderScope? = null) : FormKind {
        /** Opened in the settings and not over a page. */
        val isForAll get() = scope == ReaderScope.All && reading == null
    }
    data class Category(val tracker: String, val name: String) : FormKind
}

class FormModel(val kind: FormKind, private val app: AppModel, private val cropByHand: (() -> Unit)? = null) {
    var error by mutableStateOf<CoreException?>(null)

    private val chosenTracker = when (kind) {
        is FormKind.Page -> kind.tracker
        is FormKind.Category -> kind.tracker
        is FormKind.Reader -> null
    }
    val tracker get() = chosenTracker?.let { id -> app.trackers.firstOrNull { it.id == id } } ?: app.tracker

    /** The form comes from the core, which can't say when it changes. */
    private data class LoadedForm(val tracker: Tracker, val settings: Int, val reader: Int, val library: Int?)
    private var cachedForm: Pair<LoadedForm, List<FormSection>>? = null
    val sections: List<FormSection>
        get() {
            val state = LoadedForm(tracker, AppSettings.revision, ReaderSettings.revision, app.library(tracker)?.revision)
            cachedForm?.let { (at, sections) -> if (at == state) return sections }
            return app.core.showErrors {
                when (kind) {
                    is FormKind.Page -> settingsForm(kind.page, tracker.id, AppLock.authenticationName)
                    is FormKind.Reader -> readerForm(kind.scope, kind.usual, kind.part, kind.reading)
                    is FormKind.Category -> categoryForm(kind.tracker, kind.name)
                }
            }.orEmpty().map { section ->
                // Older phones have none.
                if (Build.VERSION.SDK_INT >= 31) section else section.copy(rows = section.rows.filter { it.id != "phoneColors" })
            }.also { cachedForm = state to it }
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
        if (id == "cropByHand") return cropByHand?.invoke() ?: Unit
        if (kind !is FormKind.Page) return apply(id, value)
        when (val requirement = settingRequirement(id, value)) {
            SettingRequirement.Nothing -> apply(id, value)
            SettingRequirement.Notifications -> app.scope.launch {
                error = failure {
                    Notifications.requestPermission()
                    apply(id, value)
                }
            }
            is SettingRequirement.Authentication -> app.scope.launch {
                // Without a screen lock there is nothing to ask when the lock is turned off.
                val isAllowed = if (requirement.needsLock) AppLock.canLock() && AppLock.authenticate(requirement.reason) else !AppLock.hasScreenLock || AppLock.authenticate(requirement.reason)
                if (isAllowed) apply(id, value)
            }
        }
    }

    private fun apply(id: String, value: FormValue) {
        if (kind is FormKind.Reader && value is FormValue.Number) return ReaderSettings.slide(app, kind.scope, id, value) { error = it }
        try {
            when (kind) {
                is FormKind.Page -> app.applySettingChange(app.core.changeSetting(id, value, tracker.id))
                is FormKind.Reader -> app.core.changeReader(kind.scope, id, value)
                is FormKind.Category -> app.library(tracker)?.changeCategory(kind.name, id, value)
            }
        } catch (e: CoreException) { error = e }
        if (kind is FormKind.Reader) ReaderSettings.reload() else AppSettings.reload()
    }
}

/** Closes the settings and opens the page to crop it. Only the reader has one. */
// parity: reader.crop-by-hand
val LocalCropByHand = staticCompositionLocalOf<(() -> Unit)?> { null }

@Composable
fun rememberForm(kind: FormKind): FormModel {
    val app = app
    val cropByHand = LocalCropByHand.current
    return remember(kind) { FormModel(kind, app, cropByHand) }
}
