import Foundation
import VendettaCore

enum Dates {
    static func date(_ iso: String) -> Date? {
        let fractional = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
        return (try? fractional.parse(iso)) ?? (try? Date.ISO8601FormatStyle().parse(iso))
    }
    /// How many seconds the user's clock is ahead of UTC.
    private static var offset: Int { TimeZone.current.secondsFromGMT() }
    /// The same for all times until now, as it changes with the season.
    nonisolated static var clock: [UtcOffsetChange] {
        let zone = TimeZone.current
        var (transition, all) = (Date(timeIntervalSince1970: 0), [UtcOffsetChange]())
        while true {
            all.append(UtcOffsetChange(startsAt: Int64(transition.timeIntervalSince1970), offsetSeconds: Int32(zone.secondsFromGMT(for: transition))))
            guard let next = zone.nextDaylightSavingTimeTransition(after: transition), next > transition, next <= .now else { return all }
            transition = next
        }
    }
    /// The noon of a day that the core gives as if the clock showed UTC.
    static func local(_ startsAt: Int64) -> Date { Date(timeIntervalSince1970: TimeInterval(startsAt - Int64(offset) + 43_200)) }
    /// "Today", "Yesterday", or its whole name.
    static func day(_ date: Date) -> String {
        if Calendar.current.isDateInToday(date) || date > .now { return T.lists.today }
        if Calendar.current.isDateInYesterday(date) { return T.lists.yesterday }
        return date.text(date: .complete, time: .omitted)
    }
    /// As much as there is of "2026-03-18".
    static func partial(_ date: String) -> String {
        guard let day = parseDay(date) else { return date }
        switch date.split(separator: "-").count {
        case 1: return date
        case 2: return day.formatted(.dateTime.month(.wide).year().locale(Texts.locale))
        default: return day.text(date: .abbreviated, time: .omitted)
        }
    }
    /// What is missing of "2026-03" is the first one.
    static func parseDay(_ date: String) -> Date? {
        let parts = date.split(separator: "-").compactMap { Int($0) }
        return Calendar(identifier: .gregorian).date(from: DateComponents(year: parts.first, month: parts.count > 1 ? parts[1] : 1, day: parts.count > 2 ? parts[2] : 1))
    }
    static func isoDate(_ day: Date) -> String {
        let parts = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: day)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }
    static func age(_ iso: String) -> String? {
        date(iso).map { age($0) }
    }
    static func age(_ date: Date) -> String {
        // Clocks differ a little; nothing was updated in the future.
        if AppSettings.shared.dates == .date { return date.text(date: .abbreviated, time: .omitted) }
        return min(date, .now).formatted(.relative(presentation: .numeric, unitsStyle: .abbreviated).locale(Texts.locale))
    }
}

func readingTime(_ seconds: Int64) -> String {
    let units: Set<Duration.UnitsFormatStyle.Unit> = seconds < 60 ? [.seconds] : [.days, .hours, .minutes]
    return Duration.seconds(seconds).formatted(.units(allowed: units, width: .abbreviated, maximumUnitCount: 2).locale(Texts.locale))
}

/// Writes the dates in texts of the core.
nonisolated final class SystemDateWriter: DateWriter {
    func writeDate(startsAt: Int64, parts: DateParts) -> String {
        let day = Date.FormatStyle(locale: Texts.locale, timeZone: .gmt).day(parts == .numbers ? .twoDigits : .defaultDigits)
        let style = switch parts {
        case .dayAndMonth: day.month(.abbreviated)
        case .withYear: day.month(.abbreviated).year()
        case .numbers: day.month(.twoDigits).year()
        }
        return Date(timeIntervalSince1970: TimeInterval(startsAt)).formatted(style)
    }
}
