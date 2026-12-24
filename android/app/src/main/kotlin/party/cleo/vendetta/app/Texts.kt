package party.cleo.vendetta.app

import android.content.Context
import android.content.res.Configuration
import android.icu.text.CompactDecimalFormat
import android.icu.text.ListFormatter
import android.text.format.Formatter
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.text.NumberFormat
import java.util.Locale
import party.cleo.vendetta.core.numberForm
import party.cleo.vendetta.core.spokenLanguage
import party.cleo.vendetta.core.spokenTexts

/** What `T` says, in the language that the reader chose. See docs/TEXTS.md. */
// parity: settings.language
object Texts {
    private class Spoken(val language: String, val texts: List<String>, val locale: Locale) {
        /** For what Android writes itself. */
        val context: Context by lazy { VendettaApp.context.createConfigurationContext(Configuration().apply { setLocale(locale) }) }
    }
    /** Screens that show a text draw themselves again when it changes. */
    private var spoken by mutableStateOf(read())

    val language get() = spoken.language
    /** For dates, numbers and names of languages, so that they are in the same language as the texts around them. */
    val locale get() = spoken.locale

    fun get(index: Int): String = spoken.texts[index]
    fun get(index: Int, count: Number?, vararg values: Pair<String, String>): String {
        val text = get(index)
        val forms = if (count == null) listOf(text) else text.split('\u001f')
        val form = if (count == null) 0 else numberForm(count.toLong().coerceAtLeast(0).toULong()).toInt()
        // In one go, because a title may have braces as well.
        return hole.replace(forms[form.coerceAtMost(forms.lastIndex)]) { found -> values.firstOrNull { it.first == found.groupValues[1] }?.second ?: found.value }
    }
    private val hole = Regex("""\{(\w+)\}""")

    fun number(number: Number): String = NumberFormat.getIntegerInstance(locale).format(number.toLong())
    /** 1.2k, with the small k that sites write. */
    fun short(number: Number): String = CompactDecimalFormat.getInstance(locale, CompactDecimalFormat.CompactStyle.SHORT).format(number).replace('K', 'k')
    fun list(items: List<String>): String = ListFormatter.getInstance(locale).format(items)
    /** One after the other. Chinese and Japanese have no space between them. */
    fun sentences(vararg all: String?): String = all.filterNotNull().joinToString(if (locale.language in listOf("zh", "ja")) "" else " ")
    /** Such as "12 MB". */
    fun size(bytes: Long): String = Formatter.formatShortFileSize(spoken.context, bytes)

    /** A text that the core gave by itself, drawn again when the language changes like all others. */
    fun said(text: String): String { spoken; return text }

    /** Asks the core again, which knows what was chosen. */
    fun reload() { if (spokenLanguage() != spoken.language) spoken = read() }

    private fun read(): Spoken {
        val language = spokenLanguage()
        val own = Locale.forLanguageTag(language)
        val device = Locale.getDefault()
        // The way the reader's country writes dates stays.
        val fits = own.language == device.language && (own.script.isEmpty() || own.script == device.script)
        return Spoken(language, spokenTexts(), if (fits) device else Locale.Builder().setLocale(own).setRegion(device.country).build())
    }
}
