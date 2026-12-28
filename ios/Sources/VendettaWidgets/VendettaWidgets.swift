import SwiftUI
import WidgetKit
import WidgetShare

// iOS starts this without the app and gives it little memory, so there is no core in it. Widgets.swift in the app writes what it shows.
// Its few own texts come from texts/*.toml, by the names they have in Localizable.strings.

@main
struct VendettaWidgets: WidgetBundle {
    var body: some Widget {
        ReadingWidget()
        NewChaptersWidget()
    }
}

/// What was read last, to go on with.
struct ReadingWidget: Widget {
    var body: some WidgetConfiguration { widget(.reading, "reading") }
}
/// Series that have chapters to read.
struct NewChaptersWidget: Widget {
    var body: some WidgetConfiguration { widget(.new, "new") }
}

@MainActor private func widget(_ name: WidgetName, _ title: LocalizedStringKey) -> some WidgetConfiguration {
    StaticConfiguration(kind: name.rawValue, provider: SeriesProvider(name: name)) { SeriesWidget(entry: $0) }
        .configurationDisplayName(title)
        .supportedFamilies([.systemSmall, .systemMedium, .accessoryRectangular, .accessoryInline])
}

struct SeriesEntry: TimelineEntry {
    let date = Date.now
    let page: WidgetPage?
    /// Only boxes, where iOS shows what a widget looks like.
    var isSample = false

    static let sample = SeriesEntry(page: WidgetPage(title: "Vendetta", series: (0..<8).map { .init(title: "Vendetta", line: "Vendetta", cover: nil, address: "\($0)") },
                                               empty: "", light: .init(card: nil, text: nil, muted: nil, fill: nil), dark: .init(card: nil, text: nil, muted: nil, fill: nil)), isSample: true)
}

struct SeriesProvider: TimelineProvider {
    let name: WidgetName

    func placeholder(in context: Context) -> SeriesEntry { .sample }
    func getSnapshot(in context: Context, completion: @escaping (SeriesEntry) -> Void) {
        let entry = SeriesEntry(page: WidgetFolder.appGroup?.page(name))
        completion(context.isPreview && entry.page?.series.isEmpty != false ? .sample : entry)
    }
    /// The app says when there is something new.
    func getTimeline(in context: Context, completion: @escaping (Timeline<SeriesEntry>) -> Void) {
        let entry = SeriesEntry(page: WidgetFolder.appGroup?.page(name))
        // Right after the phone started, nothing can be read until it was unlocked once.
        completion(Timeline(entries: [entry], policy: entry.page == nil ? .after(.now.addingTimeInterval(900)) : .never))
    }
}
