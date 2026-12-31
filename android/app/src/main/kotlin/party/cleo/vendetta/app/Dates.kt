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
import java.util.concurrent.ConcurrentHashMap
import party.cleo.vendetta.core.DateStyle
import party.cleo.vendetta.core.DateParts
import party.cleo.vendetta.core.DateWriter
import party.cleo.vendetta.core.UtcOffsetChange
import party.cleo.vendetta.settings.AppSettings

object Dates {
    private class Formats(val locale: Locale) {
        val full: DateTimeFormatter = DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withLocale(locale)
        /** How the user's country writes these parts of a date. Kept, as rows ask for them while they scroll. */
        fun formatFor(parts: String): DateTimeFormatter = localeFormats.getOrPut(parts) { DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, parts), locale) }
        private val localeFormats = ConcurrentHashMap<String, DateTimeFormatter>()
        val medium get() = formatFor("yMMMd")
        val relative: RelativeDateTimeFormatter = RelativeDateTimeFormatter.getInstance(ULocale.forLocale(locale), null, RelativeDateTimeFormatter.Style.SHORT, android.icu.text.DisplayContext.CAPITALIZATION_NONE)
    }
    private var formatCache = Formats(Texts.locale)
    private val formats get() = formatCache.takeIf { it.locale == Texts.locale } ?: Formats(Texts.locale).also { formatCache = it }
    private val locale get() = Texts.locale

    fun date(iso: String): Instant? = runCatching { OffsetDateTime.parse(iso).toInstant() }.getOrNull()
    fun age(iso: String): String? = date(iso)?.let { age(it.toEpochMilli()) }

    fun age(millis: Long): String = when (AppSettings.options.dates) {
        DateStyle.DATE -> formats.medium.format(Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()))
        DateStyle.RELATIVE -> {
            // Clocks differ a little; nothing was updated in the future.
            val seconds = ((System.currentTimeMillis() - millis) / 1000).coerceAtLeast(0)
            val (unitSeconds, unit) = units.firstOrNull { seconds >= it.first } ?: units.last()
            formats.relative.format((seconds / unitSeconds).toDouble(), Direction.LAST, unit)
        }
    }

    private fun dateTime(seconds: Long) = Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault())
    /** How many seconds the user's clock is ahead of UTC since when, as it changes with the season. */
    val clock: List<UtcOffsetChange> get() {
        val (rules, now) = ZoneId.systemDefault().rules to Instant.now()
        val changes = generateSequence(Instant.EPOCH) { transition -> rules.nextTransition(transition)?.instant?.takeIf { it <= now } }
        return changes.map { UtcOffsetChange(it.epochSecond, rules.getOffset(it).totalSeconds) }.toList()
    }
    fun day(seconds: Long): LocalDate = dateTime(seconds).toLocalDate()
    fun full(day: LocalDate): String = formats.full.format(day)
    fun name(day: LocalDate): String {
        val today = LocalDate.now()
        // Clocks differ a little; nothing was updated in the future.
        return if (day >= today) T.lists.today else if (day == today.minusDays(1)) T.lists.yesterday else full(day)
    }
    /** As much as there is of "2026-03-18". */
    fun partial(date: String): String = when (date.count { it == '-' }) {
        0 -> date
        1 -> formats.formatFor("yMMMM").format(parseDay(date))
        else -> formats.medium.format(parseDay(date))
    }
    /** What is missing of "2026-03" is the first one. */
    fun parseDay(date: String): LocalDate = runCatching { LocalDate.parse((date + "-01-01").take(10)) }.getOrElse { LocalDate.now() }
    /** How the user's country writes these parts of a date. */
    fun pattern(parts: String): String = DateFormat.getBestDateTimePattern(locale, parts)
    fun dayAndMonth(seconds: Long): String = formats.formatFor("dMMM").format(dateTime(seconds))
    /** For texts of the core. */
    val writer = object : DateWriter {
        override fun writeDate(startsAt: Long, parts: DateParts): String = when (parts) {
            DateParts.DAY_AND_MONTH -> formats.formatFor("dMMM")
            DateParts.WITH_YEAR -> formats.medium
            DateParts.NUMBERS -> formats.formatFor("yMMdd")
        }.format(LocalDate.ofEpochDay(startsAt / 86_400))
    }
    fun time(seconds: Long): String = formats.formatFor(hours).format(dateTime(seconds))
    fun timeWithSeconds(seconds: Long): String = formats.formatFor(hours + "s").format(dateTime(seconds))
    fun dateAndTime(seconds: Long, isShort: Boolean = false): String = formats.formatFor((if (isShort) "yMMMd" else "yMMMMd") + hours).format(dateTime(seconds))
    /** The device says whether days have 12 or 24 hours. */
    private val hours get() = if (DateFormat.is24HourFormat(VendettaApp.context)) "Hm" else "hm"

    /** Such as "2 days, 3 hr". */
    fun durationText(seconds: Long): String {
        val parts = listOf(seconds / 86_400 to MeasureUnit.DAY, seconds / 3_600 % 24 to MeasureUnit.HOUR, seconds / 60 % 60 to MeasureUnit.MINUTE)
        val shown = parts.filter { it.first > 0 }.take(2).ifEmpty { listOf(seconds to MeasureUnit.SECOND) }.map { (number, unit) -> Measure(number, unit) }
        return MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.SHORT).formatMeasures(*shown.toTypedArray())
    }

    private val units = listOf(
        31_557_600L to RelativeUnit.YEARS, 2_629_800L to RelativeUnit.MONTHS, 604_800L to RelativeUnit.WEEKS, 86_400L to RelativeUnit.DAYS,
        3_600L to RelativeUnit.HOURS, 60L to RelativeUnit.MINUTES, 0L to RelativeUnit.SECONDS,
    ).map { (unitSeconds, unit) -> unitSeconds.coerceAtLeast(1) to unit }
}
