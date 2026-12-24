import Foundation

enum Dates {
    static func date(_ iso: String) -> Date? {
        let fractional = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
        return (try? fractional.parse(iso)) ?? (try? Date.ISO8601FormatStyle().parse(iso))
    }
    /// "Today", "Yesterday", or its whole name.
    static func day(_ date: Date) -> String {
        if Calendar.current.isDateInToday(date) || date > .now { return T.lists.today }
        if Calendar.current.isDateInYesterday(date) { return T.lists.yesterday }
        return date.text(date: .complete, time: .omitted)
    }
    static func age(_ iso: String) -> String? {
        guard let date = date(iso) else { return nil }
        // Clocks differ a little; nothing was updated in the future.
        if AppSettings.shared.dates == .date { return date.text(date: .abbreviated, time: .omitted) }
        return min(date, .now).formatted(.relative(presentation: .numeric, unitsStyle: .abbreviated).locale(Texts.locale))
    }
}

func readingTime(_ seconds: Int64) -> String {
    let units: Set<Duration.UnitsFormatStyle.Unit> = seconds < 60 ? [.seconds] : [.days, .hours, .minutes]
    return Duration.seconds(seconds).formatted(.units(allowed: units, width: .abbreviated, maximumUnitCount: 2).locale(Texts.locale))
}
