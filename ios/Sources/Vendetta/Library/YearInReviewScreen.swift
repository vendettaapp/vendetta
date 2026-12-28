import SwiftUI
import VendettaCore

/// What stands out in a year of reading, as a picture that can be shared.
// parity: history.year-in-review
struct YearInReviewScreen: View {
    let tracker: Tracker
    @State private var review: YearInReview?
    /// Nil for the last one with enough reading.
    @State private var year: Int32?
    @State private var shared: SharedImage?
    @State private var error: CoreError?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette
    @Environment(\.displayScale) private var scale
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            if let review {
                VStack(spacing: Sizes.gap) {
                    YearCard(review: review, palette: palette).clipShape(.rect(cornerRadius: palette.cornerRadius * 2, style: .continuous))
                    if review.earlierYear != nil || review.laterYear != nil {
                        HStack {
                            step(review.earlierYear, "chevron.left")
                            Spacer()
                            step(review.laterYear, "chevron.right")
                        }
                    }
                }
                .frame(maxWidth: 480)
                .padding(Sizes.margin)
                .frame(maxWidth: .infinity)
            }
        }
        .background(palette.background)
        .navigationTitle(T.statistics.yearInReview)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) { Button(T.covers.shareOrSave, systemImage: "square.and.arrow.up") { Task { await share() } }.disabled(review == nil) }
        }
        .sheet(item: $shared) { ShareSheet(files: [$0.file]).presentationDetents([.medium, .large]) }
        .alert(for: $error)
        .task(id: "\(year ?? 0) \(app.historyRevision)") {
            let clock = Dates.clock
            let found = try? await app.core.runInBackground { [tracker, year] core in core.logErrors { try $0.yearInReview(tracker: tracker.id, year: year, clock: clock) } }
            if let found, !Task.isCancelled { review = found }
        }
    }

    @ViewBuilder private func step(_ other: Int32?, _ symbol: String) -> some View {
        if let other { Button(String(other), systemImage: symbol) { year = other }.buttonStyle(.bordered).buttonBorderShape(.capsule).tint(palette.link) }
    }

    /// The covers are in memory already, because they are on the screen in the same size.
    private func share() async {
        guard let review else { return }
        let card = YearCard(review: review, palette: palette).frame(width: 400).environment(\.palette, palette).environment(\.displayScale, scale).environment(\.colorScheme, scheme)
        let renderer = ImageRenderer(content: card)
        renderer.scale = scale
        renderer.isOpaque = true
        guard let picture = renderer.uiImage?.pngData() else { return }
        do { shared = try await SharedImage.writeFile(picture, name: "\(T.statistics.yearInReview) \(review.year)") } catch { self.error = error.core }
    }
}

private struct YearCard: View {
    let review: YearInReview
    let palette: Palette

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            VStack(alignment: .leading, spacing: 0) {
                Text(String(review.year)).font(.system(size: 56, weight: .bold, design: .rounded)).foregroundStyle(palette.primary)
                Text(T.statistics.yearInReview).font(.title3.weight(.semibold)).foregroundStyle(palette.text)
            }
            // Full rows only.
            let covers = review.mostRead.prefix(review.mostRead.count < 6 ? 3 : 6)
            Grid(horizontalSpacing: Sizes.gap, verticalSpacing: Sizes.gap) {
                ForEach(0..<(covers.count + 2) / 3, id: \.self) { row in
                    GridRow {
                        ForEach(0..<3, id: \.self) { column in
                            if row * 3 + column < covers.count {
                                let item = covers[row * 3 + column].item
                                Cover(url: item.cover, isMature: item.mature)
                            } else { Color.clear.frame(height: 1) }
                        }
                    }
                }
            }
            VStack(spacing: 10) {
                line(T.statistics.readingTime, readingTime(review.seconds))
                line(T.library.chaptersRead, Texts.number(review.chapterCount))
                line(T.statistics.series, Texts.number(review.seriesCount))
                line(T.statistics.daysWithReading, Texts.number(review.activeDayCount))
                line(T.statistics.mostDaysInARow, Texts.number(review.longestStreak))
                if let month = review.busiestMonth { line(T.statistics.busiestMonth, Dates.local(month).formatted(.dateTime.month(.wide).locale(Texts.locale))) }
                if let time = review.timeOfDay { line(T.statistics.favoriteTime, time) }
                if !review.genres.isEmpty { line(T.library.genres, review.genres.joined(separator: ", ")) }
            }
            Text(String("Vendetta")).font(.footnote.weight(.semibold)).foregroundStyle(palette.muted).frame(maxWidth: .infinity)
        }
        .padding(24)
        .background(palette.card)
        .background(palette.background)
    }

    private func line(_ name: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(name).foregroundStyle(palette.muted)
            Spacer(minLength: Sizes.gap)
            Text(value).fontWeight(.semibold).foregroundStyle(palette.text).multilineTextAlignment(.trailing)
        }
        .font(.subheadline.monospacedDigit())
        .accessibilityElement(children: .combine)
    }
}
