package party.cleo.vendetta.app

import android.icu.text.MeasureFormat
import android.icu.text.RelativeDateTimeFormatter
import android.icu.text.RelativeDateTimeFormatter.Direction
import android.icu.text.RelativeDateTimeFormatter.RelativeUnit
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import android.icu.util.ULocale
import android.text.format.DateFormat
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import party.cleo.vendetta.core.DateStyle
import party.cleo.vendetta.settings.AppSettings

object Dates {
    private class Formats(val locale: Locale) {
        val medium: DateTimeFormatter = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale)
        val relative: RelativeDateTimeFormatter = RelativeDateTimeFormatter.getInstance(ULocale.forLocale(locale), null, RelativeDateTimeFormatter.Style.SHORT, android.icu.text.DisplayContext.CAPITALIZATION_NONE)
    }
    private var known = Formats(Texts.locale)
    private val formats get() = known.takeIf { it.locale == Texts.locale } ?: Formats(Texts.locale).also { known = it }
    private val locale get() = Texts.locale

    fun date(iso: String): Instant? = runCatching { OffsetDateTime.parse(iso).toInstant() }.getOrNull()
    fun age(iso: String): String? = date(iso)?.let { age(it.toEpochMilli()) }

    fun age(millis: Long): String = when (AppSettings.options.dates) {
        DateStyle.DATE -> formats.medium.format(Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()))
        DateStyle.RELATIVE -> {
            // Clocks differ a little; nothing was updated in the future.
            val seconds = ((System.currentTimeMillis() - millis) / 1000).coerceAtLeast(0)
            val (length, unit) = units.firstOrNull { seconds >= it.first } ?: units.last()
            formats.relative.format((seconds / length).toDouble(), Direction.LAST, unit)
        }
    }

    private fun at(seconds: Long) = Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault())
    fun day(seconds: Long): LocalDate = at(seconds).toLocalDate()
    fun full(day: LocalDate): String = DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withLocale(locale).format(day)
    fun name(day: LocalDate): String {
        val today = LocalDate.now()
        // Clocks differ a little; nothing was updated in the future.
        return if (day >= today) T.lists.today else if (day == today.minusDays(1)) T.lists.yesterday else full(day)
    }
    /** How the user's country writes these parts of a date. */
    fun pattern(parts: String): String = DateFormat.getBestDateTimePattern(locale, parts)
    fun dayAndMonth(seconds: Long): String = DateTimeFormatter.ofPattern(pattern("dMMM"), locale).format(at(seconds))
    fun time(seconds: Long): String = DateTimeFormatter.ofPattern(pattern(hours), locale).format(at(seconds))
    fun moment(seconds: Long, isShort: Boolean = false): String = DateTimeFormatter.ofPattern(pattern((if (isShort) "yMMMd" else "yMMMMd") + hours), locale).format(at(seconds))
    /** The device says whether days have 12 or 24 hours. */
    private val hours get() = if (DateFormat.is24HourFormat(VendettaApp.context)) "Hm" else "hm"

    /** Such as "2 days, 3 hr". */
    fun length(seconds: Long): String {
        val parts = listOf(seconds / 86_400 to MeasureUnit.DAY, seconds / 3_600 % 24 to MeasureUnit.HOUR, seconds / 60 % 60 to MeasureUnit.MINUTE)
        val shown = parts.filter { it.first > 0 }.take(2).ifEmpty { listOf(seconds to MeasureUnit.SECOND) }.map { (number, unit) -> Measure(number, unit) }
        return MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.SHORT).formatMeasures(*shown.toTypedArray())
    }

    private val units = listOf(
        31_557_600L to RelativeUnit.YEARS, 2_629_800L to RelativeUnit.MONTHS, 604_800L to RelativeUnit.WEEKS, 86_400L to RelativeUnit.DAYS,
        3_600L to RelativeUnit.HOURS, 60L to RelativeUnit.MINUTES, 0L to RelativeUnit.SECONDS,
    ).map { (length, unit) -> length.coerceAtLeast(1) to unit }
}
