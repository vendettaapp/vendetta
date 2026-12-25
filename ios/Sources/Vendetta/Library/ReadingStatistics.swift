import Charts
import SwiftUI
import VendettaCore

/// How much was read on this device in a week, a month, a year, or ever.
// parity: history.statistics
struct ReadingStatisticsScreen: View {
    let tracker: Tracker
    @State private var period = StatisticsPeriod.month
    @State private var numbers: VendettaCore.ReadingStatistics?
    /// The bar under the finger.
    @State private var picked: Date?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.perform) private var perform

    var body: some View {
        ThemedList {
            SwiftUI.Section {
                Picker(T.statistics.period, selection: $period) {
                    ForEach(StatisticsPeriod.allCases, id: \.self) { Text(Texts.said($0.label())).tag($0) }
                }
                .pickerStyle(.segmented)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }
            if let numbers {
                SwiftUI.Section { chart(numbers) }
                SwiftUI.Section {
                    LabeledContent(T.statistics.series, value: Texts.number(numbers.series))
                    LabeledContent(T.statistics.daysWithReading, value: Texts.number(numbers.days))
                    LabeledContent(T.statistics.daysInARow, value: Texts.number(numbers.streak))
                }
                .monospacedDigit()
                if !numbers.mostRead.isEmpty {
                    SwiftUI.Section(T.statistics.mostRead) { ForEach(numbers.mostRead, id: \.item.id) { row($0) } }
                }
            }
        }
        .contentMargins(.top, 8, for: .scrollContent)
        .navigationTitle(T.statistics.statistics)
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: period, initial: true, load)
        .onChange(of: app.readings, load)
    }

    private func load() {
        picked = nil
        numbers = try? app.core.readingStatistics(tracker: tracker.id, period: period, offset: Int32(TimeZone.current.secondsFromGMT()))
    }

    private func chart(_ numbers: VendettaCore.ReadingStatistics) -> some View {
        let unit: Calendar.Component = switch numbers.span { case .day: .day; case .month: .month; case .year: .year }
        let shown = picked.flatMap { date in numbers.bars.last { start($0) <= date } }
        // Hours or minutes, whichever makes round lines.
        let inHours = (numbers.bars.map(\.seconds).max() ?? 0) >= 2 * 3600
        return VStack(alignment: .leading, spacing: Sizes.gap) {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                Text(time(shown?.seconds ?? numbers.seconds)).font(.title2.bold()).foregroundStyle(palette.text)
                Text(shown.map { "\(name($0, numbers.span)) · \(chapters($0.chapters))" } ?? chapters(numbers.chapters)).font(.footnote).foregroundStyle(palette.muted)
            }
            .monospacedDigit()
            Chart(numbers.bars, id: \.startsAt) { bar in
                BarMark(x: .value("Date", start(bar), unit: unit, calendar: Self.calendar), y: .value(inHours ? "Hours" : "Minutes", Double(bar.seconds) / (inHours ? 3600 : 60)), width: .ratio(0.7))
                    .foregroundStyle(palette.primary.opacity(shown == nil || shown == bar ? 1 : 0.35))
                    .cornerRadius(3)
                    .accessibilityLabel(name(bar, numbers.span))
                    .accessibilityValue("\(time(bar.seconds)), \(chapters(bar.chapters))")
            }
            .chartXSelection(value: $picked)
            .chartYAxis {
                AxisMarks(values: .automatic(desiredCount: 3)) { value in
                    AxisGridLine().foregroundStyle(palette.muted.opacity(0.25))
                    AxisValueLabel { if let number = value.as(Double.self) { Text(inHours ? T.statistics.hoursShort(number: number.formatted(.number.locale(Texts.locale))) : T.statistics.minutesShort(number: number.formatted(.number.locale(Texts.locale)))) } }.foregroundStyle(palette.muted)
                }
            }
            .chartXAxis {
                AxisMarks(values: .stride(by: unit, count: gap(numbers), calendar: Self.calendar)) { value in
                    AxisValueLabel(centered: true) {
                        if let date = value.as(Date.self) { Text(date.formatted(short(numbers.span))) }
                    }
                    .foregroundStyle(palette.muted)
                }
            }
            .frame(height: 170)
        }
        .padding(.vertical, 6)
    }

    /// The core counts in the reader's days and gives them as if in UTC, so they are read and written that way.
    private static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }()
    private func start(_ bar: ReadingBar) -> Date { Date(timeIntervalSince1970: TimeInterval(bar.startsAt)) }
    private func gap(_ numbers: VendettaCore.ReadingStatistics) -> Int { numbers.bars.count > 24 ? 7 : max((numbers.bars.count + 5) / 7, 1) }
    private func short(_ span: BarSpan) -> Date.FormatStyle {
        let plain = Date.FormatStyle(locale: Texts.locale, timeZone: .gmt)
        return switch span {
        case .day: period == .week ? plain.weekday(.abbreviated) : plain.day().month(.abbreviated)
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
    private func time(_ seconds: Int64) -> String { readingTime(seconds) }
    private func chapters(_ count: UInt32) -> String { count == 0 ? T.statistics.noChapter : T.counts.chapters(count) }

    private func row(_ read: ReadSeries) -> some View {
        Button { perform.series(read.item, from: "statistics \(read.item.id)") } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: read.item.cover, width: Sizes.cover, isMature: read.item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(read.item.title).font(.subheadline.weight(.semibold)).foregroundStyle(palette.text).lineLimit(2)
                    Text(chapters(read.chapters)).font(.footnote).foregroundStyle(palette.muted)
                }
                Spacer(minLength: 0)
                Text(time(read.seconds)).font(.caption).foregroundStyle(palette.muted)
            }
            .monospacedDigit()
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .contextMenu { SeriesMenu(item: read.item) }
    }
}
