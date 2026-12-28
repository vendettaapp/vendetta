import SwiftUI
import VendettaCore

/// What came out lately of the series that are being read, and what should come out soon, by day.
// parity: library.releases, library.expected
struct ReleasesScreen: View {
    let tracker: Tracker
    @State private var showsExpected = false
    /// Nothing until it is known, instead of saying that there is nothing.
    @State private var days: [AgendaDay]?
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app

    var body: some View {
        List {
            ForEach(days ?? [], id: \.self) { day in
                DayHeading(day: day.title ?? Date(timeIntervalSince1970: TimeInterval(day.timestamp)).text(date: .complete, time: .omitted)).pagePart(top: 14, bottom: 4)
                ForEach(Array(day.rows.enumerated()), id: \.element) { index, row in
                    HistoryRow(item: row.item, text: row.text, continues: !showsExpected && !row.isRead, isMuted: row.isRead)
                        .seriesMenu(row.item) { SeriesMenu(item: row.item) }
                        .pageRow(index, palette)
                }
            }
        }
        .pageList()
        .overlay {
            if days?.isEmpty == true {
                ContentUnavailableView(showsExpected ? T.agenda.nothingExpected : T.agenda.nothingNew, systemImage: "calendar", description: Text(showsExpected ? T.agenda.nothingExpectedText : T.agenda.nothingNewText))
            }
        }
        .refreshable { await app.library?.refresh(force: true) }
        .themedBackground(palette)
        .navigationTitle(T.library.newChapters)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(BarColor())
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("", selection: $showsExpected) {
                    Text(T.agenda.out).tag(false)
                    Text(T.agenda.expected).tag(true)
                }
                .pickerStyle(.segmented)
                .fixedSize()
            }
        }
        .onChange(of: showsExpected) { days = nil }
        .task(id: "\(showsExpected) \(app.library?.revision ?? 0) \(app.historyRevision)") {
            let offset = Int32(TimeZone.current.secondsFromGMT())
            let found = try? await app.core.runInBackground { [tracker, showsExpected] in
                $0.logErrors { try showsExpected ? $0.expectedReleases(tracker: tracker.id, offset: offset) : $0.newReleases(tracker: tracker.id, offset: offset) }
            }
            if let found, !Task.isCancelled { days = found }
        }
    }
}
