package party.cleo.vendetta.app

import android.content.Context
import android.content.res.Configuration
import android.icu.text.CompactDecimalFormat
import android.icu.text.ListFormatter
import android.text.format.Formatter
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.text.DecimalFormat
import java.text.DecimalFormatSymbols
import java.text.NumberFormat
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import party.cleo.vendetta.core.currentLanguage
import party.cleo.vendetta.core.localizedTexts
import party.cleo.vendetta.core.pluralForm

/** What `T` says, in the language that the user chose. See docs/TEXTS.md. */
// parity: settings.language
object Texts {
    private class LocalizedTexts(val language: String, val texts: List<String>, val locale: Locale) {
        /** For what Android writes itself. */
        val context: Context by lazy { VendettaApp.context.createConfigurationContext(Configuration().apply { setLocale(locale) }) }
        // Lists ask for these with every row that scrolls in, and they take long to make.
        val integerFormat: NumberFormat = NumberFormat.getIntegerInstance(locale)
        val compactFormat: CompactDecimalFormat = CompactDecimalFormat.getInstance(locale, CompactDecimalFormat.CompactStyle.SHORT)
        val score = DecimalFormat("0.#", DecimalFormatSymbols.getInstance(locale))
        val forms = ConcurrentHashMap<Long, Int>()
        val names = ConcurrentHashMap<Any, String>()
    }
    /** Screens that show a text draw themselves again when it changes. */
    private var current by mutableStateOf(read())

    val language get() = current.language
    /** For dates, numbers and names of languages, so that they are in the same language as the texts around them. */
    val locale get() = current.locale

    fun get(index: Int): String = current.texts[index]
    fun get(index: Int, count: Number?, vararg values: Pair<String, String>): String {
        val text = get(index)
        val forms = if (count == null) listOf(text) else text.split('\u001f')
        val form = if (count == null) 0 else count.toLong().coerceAtLeast(0).let { current.forms.getOrPut(it) { pluralForm(it.toULong()).toInt() } }
        // In one go, because a title may have braces as well.
        return placeholder.replace(forms[form.coerceAtMost(forms.lastIndex)]) { found -> values.firstOrNull { it.first == found.groupValues[1] }?.second ?: found.value }
    }
    private val placeholder = Regex("""\{(\w+)\}""")

    fun number(number: Number): String = current.integerFormat.let { synchronized(it) { it.format(number.toLong()) } }
    /** 1.2k, with the small k that sites write. */
    fun short(number: Number): String = current.compactFormat.let { synchronized(it) { it.format(number) } }.replace('K', 'k')
    fun score(value: Double): String = current.score.let { synchronized(it) { it.format(value) } }
    fun list(items: List<String>): String = ListFormatter.getInstance(locale).format(items)
    /** One after the other. Chinese and Japanese have no space between them. */
    fun joinSentences(vararg all: String?): String = all.filterNotNull().joinToString(if (locale.language in listOf("zh", "ja")) "" else " ")
    /** Such as "12 MB". */
    fun size(bytes: Long): String = Formatter.formatShortFileSize(current.context, bytes)

    /** A text that the core gave by itself, drawn again when the language changes like all others. */
    fun observed(text: String): String { current; return text }

    /** The same for what rows of long lists say. The core is asked once for each. */
    fun labeled(what: Any, label: () -> String): String = current.names.getOrPut(what, label)

    /** Asks the core again, which knows what was chosen. */
    fun reload() { if (currentLanguage() != current.language) current = read() }

    private fun read(): LocalizedTexts {
        val language = currentLanguage()
        val own = Locale.forLanguageTag(language)
        val device = Locale.getDefault()
        // The way the user's country writes dates stays.
        val fits = own.language == device.language && (own.script.isEmpty() || own.script == device.script)
        return LocalizedTexts(language, localizedTexts(), if (fits) device else Locale.Builder().setLocale(own).setRegion(device.country).build())
    }
}
