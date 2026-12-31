import Charts
import SwiftUI
import VendettaCore

/// How much was read on this device in a week, a month, a year, or ever.
// parity: history.statistics
struct ReadingStatisticsScreen: View {
    let tracker: Tracker
    @State private var period = StatisticsPeriod.month
    @State private var periodsBack: UInt32 = 0
    @State private var numbers: VendettaCore.ReadingStatistics?
    @State private var opened: ReadingShare?
    @Environment(AppModel.self) private var app

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                Picker(T.statistics.period, selection: Binding { period } set: { (period, periodsBack) = ($0, 0) }) {
                    ForEach(StatisticsPeriod.allCases, id: \.self) { Text(Texts.observed($0.label())).tag($0) }
                }
                .pickerStyle(.segmented)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }
            if let numbers {
                SwiftUI.Section {
                    // parity: history.earlier-statistics
                    if period != .all { PeriodHeader(title: title(numbers), note: change(numbers), hasEarlier: numbers.hasEarlier, back: $periodsBack).padding(.vertical, 6) }
                    ReadingChart(numbers: numbers).id(numbers.bars.first?.startsAt)
                }
                SwiftUI.Section {
                    LabeledContent(T.statistics.series, value: Texts.number(numbers.seriesCount))
                    LabeledContent(T.statistics.daysWithReading, value: Texts.number(numbers.activeDayCount))
                    // These two are about today and about all time, not about a period of the past.
                    if periodsBack == 0 {
                        LabeledContent(T.statistics.daysInARow, value: Texts.number(numbers.streak))
                        LabeledContent(T.statistics.mostDaysInARow, value: Texts.number(numbers.longestStreak))
                    }
                    NavigationLink(T.statistics.calendar) { ReadingCalendarScreen(tracker: tracker) }
                    if numbers.hasYearInReview { NavigationLink(T.statistics.yearInReview) { YearInReviewScreen(tracker: tracker) } }
                }
                .monospacedDigit()
                if !numbers.mostRead.isEmpty {
                    SwiftUI.Section(T.statistics.mostRead) { ForEach(numbers.mostRead, id: \.item.id) { ReadSeriesRow(read: $0) } }
                }
                ForEach(numbers.breakdowns, id: \.title) { part in
                    SwiftUI.Section(part.title) {
                        ForEach(part.shares, id: \.name) { share in BreakdownRow(name: share.name, value: readingTime(share.seconds), share: share.share) { opened = share } }
                    }
                    .monospacedDigit()
                }
            }
        }
        .contentMargins(.top, 8, for: .scrollContent)
        .navigationTitle(T.statistics.statistics)
        .navigationBarTitleDisplayMode(.inline)
        .navigationDestination(item: $opened) { share in
            ThemedList { ForEach(share.series, id: \.item.id) { ReadSeriesRow(read: $0) } }
                .navigationTitle(share.name)
                .navigationBarTitleDisplayMode(.inline)
        }
        .task(id: "\(period) \(periodsBack) \(app.historyRevision)") { await load() }
    }

    private func load() async {
        let clock = Dates.clock
        let found = try? await app.core.runInBackground { [tracker, period, periodsBack] in $0.logErrors { try $0.readingStatistics(tracker: tracker.id, period: period, back: periodsBack, clock: clock) } }
        guard let found, !Task.isCancelled else { return }
        numbers = found
    }
    private func title(_ numbers: VendettaCore.ReadingStatistics) -> String {
        // The days are given as if in UTC. At noon, because an interval that ends at midnight could be written with the day before.
        let noon = { (day: Int64) in Date(timeIntervalSince1970: TimeInterval(day + 43_200)) }
        let days = noon(numbers.startsAt)..<noon(numbers.endsAt)
        let plain = Date.IntervalFormatStyle(locale: Texts.locale, timeZone: .gmt).month(.abbreviated).year()
        return days.formatted(numbers.span == .day ? plain.day() : plain)
    }
    /// Less than a minute isn't worth a line.
    private func change(_ numbers: VendettaCore.ReadingStatistics) -> String? {
        guard let change = numbers.changeSeconds, abs(change) >= 60 else { return nil }
        return change > 0 ? T.statistics.moreThanBefore(time: readingTime(change)) : T.statistics.lessThanBefore(time: readingTime(-change))
    }
}

/// The dates of a month or another period, between arrows to the one before and the one after.
private struct PeriodHeader: View {
    let title: String
    let note: String?
    let hasEarlier: Bool
    @Binding var back: UInt32
    @Environment(\.palette) private var palette

    var body: some View {
        HStack {
            arrow("chevron.left", T.statistics.earlier, isOn: hasEarlier) { back += 1 }
            VStack(spacing: Sizes.lines) {
                Text(title).font(.headline).foregroundStyle(palette.text)
                if let note { Text(note).font(.footnote.monospacedDigit()).foregroundStyle(palette.muted) }
            }
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            arrow("chevron.right", T.statistics.later, isOn: back > 0) { back -= 1 }
        }
        .buttonStyle(.plain)
    }

    private func arrow(_ symbol: String, _ label: String, isOn: Bool, _ action: @escaping () -> Void) -> some View {
        Button(label, systemImage: symbol, action: action).labelStyle(.iconOnly).font(.body.weight(.semibold)).foregroundStyle(palette.link)
            .frame(width: 44, height: 44).contentShape(.rect).disabled(!isOn).opacity(isOn ? 1 : 0.3)
    }
}

/// A bar for each day, month or year. Holding one shows its numbers.
struct ReadingChart: View {
    let numbers: VendettaCore.ReadingStatistics
    /// The bar under the finger.
    @State private var picked: Date?
    @Environment(\.palette) private var palette

    var body: some View {
        let unit: Calendar.Component = switch numbers.span { case .day: .day; case .month: .month; case .year: .year }
        let shown = picked.flatMap { date in numbers.bars.last { start($0) <= date } }
        // Hours or minutes, whichever makes round lines.
        let inHours = (numbers.bars.map(\.seconds).max() ?? 0) >= 2 * 3600
        return VStack(alignment: .leading, spacing: Sizes.gap) {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(readingTime(shown?.seconds ?? numbers.seconds)).font(.title2.bold()).foregroundStyle(palette.text)
                Text(shown.map { "\(name($0, numbers.span)) · \(finished($0.chapterCount))" } ?? finished(numbers.chapterCount)).font(.footnote).foregroundStyle(palette.muted)
            }
            .monospacedDigit()
            Chart(numbers.bars, id: \.startsAt) { bar in
                BarMark(x: .value("Date", start(bar), unit: unit, calendar: Self.calendar), y: .value(inHours ? "Hours" : "Minutes", Double(bar.seconds) / (inHours ? 3600 : 60)), width: .ratio(0.7))
                    .foregroundStyle(palette.mark.opacity(shown == nil || shown == bar ? 1 : 0.35))
                    .cornerRadius(3)
                    .accessibilityLabel(name(bar, numbers.span))
                    .accessibilityValue("\(readingTime(bar.seconds)), \(finished(bar.chapterCount))")
            }
            .chartXSelection(value: $picked)
            .chartYAxis {
                AxisMarks(values: .automatic(desiredCount: 3)) { value in
                    AxisGridLine().foregroundStyle(palette.muted.opacity(0.25))
                    AxisValueLabel { if let number = value.as(Double.self) { Text(inHours ? T.statistics.hoursShort(number: number.formatted(.number.locale(Texts.locale))) : T.statistics.minutesShort(number: number.formatted(.number.locale(Texts.locale)))) } }.foregroundStyle(palette.muted)
                }
            }
            .chartXAxis {
                // Under the middle of their own bar, however many bars there are for each.
                AxisMarks(values: stride(from: 0, to: numbers.bars.count, by: gap(numbers)).map { middle(numbers.bars[$0], unit) }) { value in
                    // A label begins at its place. One without a width stands on both sides of it.
                    AxisValueLabel(horizontalSpacing: 0) {
                        if let date = value.as(Date.self) { Text(date.formatted(short(numbers.span))).fixedSize().frame(width: 1) }
                    }
                    .foregroundStyle(palette.muted)
                }
            }
            .frame(height: 170)
        }
        .padding(.vertical, 6)
    }

    /// The core counts in the user's days and gives them as if in UTC, so they are read and written that way.
    private static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }()
    private func start(_ bar: ReadingBar) -> Date { Date(timeIntervalSince1970: TimeInterval(bar.startsAt)) }
    private func middle(_ bar: ReadingBar, _ unit: Calendar.Component) -> Date {
        let whole = Self.calendar.dateInterval(of: unit, for: start(bar))
        return start(bar).addingTimeInterval((whole?.duration ?? 0) / 2)
    }
    private func gap(_ numbers: VendettaCore.ReadingStatistics) -> Int { numbers.bars.count > 24 ? 7 : max((numbers.bars.count + 5) / 7, 1) }
    private func short(_ span: BarSpan) -> Date.FormatStyle {
        let plain = Date.FormatStyle(locale: Texts.locale, timeZone: .gmt)
        return switch span {
        case .day: numbers.bars.count <= 7 ? plain.weekday(.abbreviated) : plain.day().month(.abbreviated)
        case .month: plain.month(.abbreviated)
        case .year: plain.year()
        }
    }
    private func name(_ bar: ReadingBar, _ span: BarSpan) -> String {
        let plain = Date.FormatStyle(locale: Texts.locale, timeZone: .gmt)
        let style = switch span {
        case .day: plain.weekday(.wide).day().month(.wide)
        case .month: plain.month(.wide).year()
        case .year: plain.year()
        }
        return start(bar).formatted(style)
    }
}

private func finished(_ count: UInt32) -> String { count == 0 ? T.statistics.noChapter : T.counts.chapters(count) }

private struct ReadSeriesRow: View {
    let read: SeriesReadingTime
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        Button { perform.series(read.item, from: "statistics \(read.item.id)") } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: read.item.cover, width: Sizes.cover, isMature: read.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(read.item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2)
                    Text(finished(read.chapterCount)).font(.footnote).foregroundStyle(palette.muted)
                }
                Spacer(minLength: 0)
                Text(readingTime(read.seconds)).font(.caption).foregroundStyle(palette.muted)
            }
            .monospacedDigit()
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .seriesMenu(read.item) { SeriesMenu(item: read.item) }
    }
}

/// The days of a month, darker the more was read, and what it was.
// parity: history.calendar
private struct ReadingCalendarScreen: View {
    let tracker: Tracker
    @State private var monthsBack: UInt32 = 0
    @State private var month: ReadingMonth?
    /// The day that was tapped, with what was read on it.
    @State private var day: Int64?
    @State private var onDay: [SeriesReadingTime] = []
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    private static let columns = Array(repeating: GridItem(.flexible(), spacing: 6), count: 7)

    var body: some View {
        ThemedList {
            if let month {
                SwiftUI.Section { calendar(month) }
                let read = day == nil ? month.readSeries : onDay
                if !read.isEmpty {
                    SwiftUI.Section(day.map { name($0, .dateTime.weekday(.wide).day().month(.wide)) } ?? T.statistics.mostRead) {
                        ForEach(read, id: \.item.id) { ReadSeriesRow(read: $0) }
                    }
                }
            }
        }
        .navigationTitle(T.statistics.calendar)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: "\(monthsBack) \(app.historyRevision)") { await load() }
        .task(id: day) {
            guard let day else { return onDay = [] }
            let (id, clock) = (tracker.id, Dates.clock)
            let found = try? await app.core.runInBackground { core in core.logErrors { try $0.seriesReadOnDay(tracker: id, startsAt: day, clock: clock) } }
            if !Task.isCancelled { onDay = found ?? [] }
        }
    }

    private func load() async {
        // Weeks begin on another day in each country. The system counts from Sunday, as 1.
        let (start, clock) = (UInt8((Calendar.current.firstWeekday + 5) % 7), Dates.clock)
        let found = try? await app.core.runInBackground { [tracker, monthsBack] in $0.logErrors { try $0.readingMonth(tracker: tracker.id, back: monthsBack, weekStart: start, clock: clock) } }
        guard let found, !Task.isCancelled else { return }
        (month, day) = (found, nil)
    }

    private func calendar(_ month: ReadingMonth) -> some View {
        VStack(spacing: Sizes.gap) {
            PeriodHeader(title: name(month.startsAt, .dateTime.month(.wide).year()), note: "\(readingTime(month.seconds)) · \(finished(month.chapterCount))", hasEarlier: month.hasEarlierMonths, back: $monthsBack)
            LazyVGrid(columns: Self.columns, spacing: 6) {
                ForEach(Array(weekdays.enumerated()), id: \.offset) { _, name in Text(name).font(.caption2.weight(.semibold)).foregroundStyle(palette.muted).accessibilityHidden(true) }
                ForEach(0..<Int(month.leadingBlankCount), id: \.self) { _ in Color.clear.frame(height: 1) }
                ForEach(Array(month.days.enumerated()), id: \.element.startsAt) { index, day in cell(day, index + 1) }
            }
        }
        .padding(.vertical, 6)
        .buttonStyle(.plain)
    }

    private var weekdays: [String] {
        // The names are in the app's language, but weeks begin where the phone says, as in the grid.
        let first = Calendar.current.firstWeekday - 1
        var calendar = Calendar.current
        calendar.locale = Texts.locale
        let names = calendar.veryShortStandaloneWeekdaySymbols
        return Array(names[first...] + names[..<first])
    }

    private func cell(_ cell: CalendarDay, _ number: Int) -> some View {
        let shape = RoundedRectangle(cornerRadius: 8)
        return Button { day = day == cell.startsAt ? nil : cell.startsAt } label: {
            Text(Texts.number(number)).font(.footnote.monospacedDigit().weight(.semibold))
                .foregroundStyle(cell.intensity > 2 ? palette.onMark : cell.intensity > 0 ? palette.text : palette.muted)
                .frame(maxWidth: .infinity, minHeight: 38)
                .background(cell.intensity == 0 ? AnyShapeStyle(palette.fill.opacity(0.4)) : AnyShapeStyle(palette.mark.opacity(0.1 + 0.225 * Double(cell.intensity))), in: shape)
                .overlay { if day == cell.startsAt { shape.strokeBorder(palette.text, lineWidth: 2) } }
                .contentShape(.rect)
        }
        .disabled(cell.intensity == 0)
        .accessibilityLabel(name(cell.startsAt, .dateTime.day().month(.wide)))
        .accessibilityAddTraits(day == cell.startsAt ? .isSelected : [])
    }

    private func name(_ startsAt: Int64, _ style: Date.FormatStyle) -> String { Dates.local(startsAt).formatted(style.locale(Texts.locale)) }
}

/// How long and how much one series was read.
// parity: series.reading
struct SeriesReadingScreen: View {
    let reading: SeriesReadingStatistics
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                SwiftUI.Section { ReadingChart(numbers: reading.statistics) }
                SwiftUI.Section {
                    if let seconds = reading.secondsPerChapter { LabeledContent(T.statistics.timePerChapter, value: readingTime(seconds)) }
                    LabeledContent(T.statistics.daysWithReading, value: Texts.number(reading.statistics.activeDayCount))
                    LabeledContent(T.statistics.firstRead, value: name(reading.firstReadDay))
                    LabeledContent(T.statistics.lastRead, value: name(reading.lastReadDay))
                }
                .monospacedDigit()
            }
            .navigationTitle(T.statistics.yourReading)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
    }
    private func name(_ startsAt: Int64) -> String { Dates.local(startsAt).text(date: .abbreviated, time: .omitted) }
}
