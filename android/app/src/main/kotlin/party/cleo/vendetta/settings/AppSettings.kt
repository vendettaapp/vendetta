package party.cleo.vendetta.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.AppOptions
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.usualAppOptions

/** The core's settings, kept at hand for screens that read them while drawing. */
object AppSettings {
    private var core: Vendetta? = null
    var options: AppOptions by mutableStateOf(usualAppOptions())
        private set
    /** Goes up with every change, for what isn't in `options`. */
    var changes by mutableIntStateOf(0)
        private set

    fun change(edit: (AppOptions) -> AppOptions) {
        val new = edit(options)
        if (new == options) return
        val core = core
        // What wasn't kept doesn't count either.
        if (core != null && core.attempt { setAppOptions(new) } == null) return
        options = new
        changes += 1
    }

    fun attach(core: Vendetta) {
        this.core = core
        reload()
    }
    /** After the core changed them itself. */
    fun reload() {
        core?.quietly { appOptions() }?.let { options = it }
        Texts.reload()
        changes += 1
    }
}
