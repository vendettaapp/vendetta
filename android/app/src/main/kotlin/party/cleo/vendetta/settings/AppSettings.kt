package party.cleo.vendetta.settings

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import party.cleo.vendetta.app.DnsResolver
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.AppOptions
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.defaultAppOptions

/** The core's settings, kept at hand for screens that read them while drawing. */
object AppSettings {
    private const val EINK_KEY = "eink"
    private val preferences get() = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)
    private var core: Vendetta? = null
    var options: AppOptions by mutableStateOf(defaultAppOptions().copy(usesEink = preferences.getBoolean(EINK_KEY, false)))
        private set
    /** Goes up with every change, for what isn't in `options`. */
    var revision by mutableIntStateOf(0)
        private set

    fun update(edit: (AppOptions) -> AppOptions) {
        val new = edit(options)
        if (new == options) return
        val core = core
        // What wasn't kept doesn't count either.
        if (core != null && core.showErrors { setAppOptions(new) } == null) return
        use(new)
        revision += 1
    }

    fun setCore(core: Vendetta) {
        this.core = core
        reload()
    }
    /** After the core changed them itself. */
    fun reload() {
        core?.logErrors { appOptions() }?.let(::use)
        Texts.reload()
        revision += 1
    }
    private fun use(new: AppOptions) {
        options = new
        DnsResolver.setProvider(new.dnsProvider)
        // For the screens that are shown while the library isn't open, or can't be.
        preferences.edit { putBoolean(EINK_KEY, new.usesEink == true) }
    }
}

fun List<String>.toggled(value: String) = if (value in this) this - value else this + value
