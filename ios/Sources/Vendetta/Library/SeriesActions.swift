import SwiftUI
import VendettaCore

/// The statuses that a series can be added with.
struct AddButtons: View {
    let item: SeriesItem
    let library: LibraryModel
    let options: TrackingOptions

    var body: some View {
        ForEach(options.statuses, id: \.self) { status in
            Button(Texts.observed(status.label()), systemImage: status.symbol) {
                library.set(Tracking(status: status, chapter: nil, volume: nil, score: nil), for: item)
            }
        }
    }
}

struct TightLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) { configuration.icon; configuration.title }
    }
}

/// Adding a series and reading it, next to each other. Once it was added, its tracking takes the first place.
// parity: series.buttons, series.continue
struct SeriesActions: View {
    let tracker: Tracker
    let item: SeriesItem
    let chapters: ChapterListModel?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        let isTracked = app.library?.entry(item.id) != nil
        let start = chapters?.resume
        // The buttons stay while chapters are being selected, so that the list doesn't move under the finger.
        let isSelecting = chapters?.selection != nil
        if tracker.tracking != nil || start != nil {
            VStack(spacing: Sizes.gap) {
                if let options = tracker.tracking, isTracked { TrackingCard(tracker: tracker.id, options: options, item: item) }
                LabelValueLayout(spacing: Sizes.gap, below: Sizes.gap) {
                    if let options = tracker.tracking, let library = app.library, !isTracked {
                        if tracker.account != nil {
                            Menu { AddButtons(item: item, library: library, options: options) } label: { button(T.library.addToLibrary, "plus", isMain: start == nil) }
                        } else {
                            SignInButton(tracker: tracker) { button(T.library.signInToTrack, "person", isMain: start == nil) }
                        }
                    }
                    if let start { Button { chapters?.open(start) } label: { button(start.label, "play.fill", isMain: true) }.disabled(isSelecting) }
                }
                // parity: series.after-break
                if let again = chapters?.recap {
                    Button { chapters?.open(again) } label: { Text(again.label).font(.footnote.weight(.medium)).foregroundStyle(palette.link).lines(1).frame(minHeight: 32).expandHitArea(32) }.disabled(isSelecting)
                }
            }
            .buttonStyle(.plain)
            .padding(.horizontal, Sizes.margin)
        }
    }

    private func button(_ title: String, _ symbol: String, isMain: Bool) -> some View {
        Label(title, systemImage: symbol).labelStyle(TightLabel())
            .font(.subheadline.weight(.semibold)).lines(1).minimumScaleFactor(0.75)
            .foregroundStyle(isMain ? palette.onPrimary : palette.text)
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity, minHeight: 48)
            .background(isMain ? palette.primary : palette.fill, in: palette.control)
            .contentShape(palette.control)
    }
}

/// Status, progress and score of one series.
// parity: series.tracking
private struct TrackingCard: View {
    let tracker: String
    let options: TrackingOptions
    let item: SeriesItem
    @State private var isEditing = false
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        if let library = app.library, let entry = library.entry(item.id) { card(entry, library) }
    }

    private func card(_ entry: LibraryEntry, _ library: LibraryModel) -> some View {
        let tracking = entry.tracking
        return StatCells(count: options.score == nil ? 2 : 3, line: 32) {
            Menu {
                Picker(T.library.status, selection: Binding(get: { tracking.status }, set: { new in change(library, tracking) { $0 = $0.withStatus(status: new, item: entry.item) } })) {
                    ForEach(options.statuses, id: \.self) { Label(Texts.observed($0.label()), systemImage: $0.symbol).tag($0) }
                }
            } label: {
                ValueCell(title: T.library.status) {
                    Label(Texts.observed(tracking.status.label()), systemImage: tracking.status.symbol).labelStyle(TightLabel()).foregroundStyle(tracking.status.color(palette))
                }
            }
            Button { isEditing = true } label: {
                ValueCell(title: T.library.chapter2) {
                    HStack(spacing: 2) {
                        Text(chapterNumberText(number: entry.lastRead, volumes: entry.volumes)).lineLimit(1).minimumScaleFactor(0.7)
                        if let total = chapterTotal(latest: item.chapter, volumes: entry.volumes) { Text("/ \(total)").foregroundStyle(palette.muted) }
                    }
                    .monospacedDigit()
                }
            }
            .accessibilityHint(T.library.editsProgress)
            if let scale = options.score {
                Menu {
                    Picker(T.library.score, selection: Binding(get: { tracking.score }, set: { new in change(library, tracking) { $0.score = new } })) {
                        Text(T.library.noScore).tag(Double?.none)
                        ForEach(scale.choices(current: tracking.score), id: \.self) { Text(score($0)).tag(Double?.some($0)) }
                    }
                } label: {
                    ValueCell(title: T.library.score) {
                        if let value = tracking.score {
                            Label(score(value), systemImage: "star.fill").labelStyle(TightLabel()).foregroundStyle(palette.star)
                        } else {
                            Text("–")
                        }
                    }
                }
            }
        }
        .buttonStyle(.plain)
        .foregroundStyle(palette.text)
        .padding(.vertical, 8)
        .background(palette.card, in: palette.panel)
        .overlay { palette.panel.strokeBorder(palette.border, lineWidth: 0.5) }
        .reportsOpenSheet(while: isEditing)
        .sheet(isPresented: $isEditing) {
            TrackingEditor(tracker: tracker, item: item, options: options, original: tracking) { library.set($0, for: item) }
                .opaqueSheet()
        }
    }

    private func change(_ library: LibraryModel, _ tracking: Tracking, _ edit: (inout Tracking) -> Void) {
        var copy = tracking
        edit(&copy)
        library.set(copy, for: item)
    }
}
