import SwiftUI
import VendettaCore

/// Series that are in the library twice, and those whose status is probably out of date.
// parity: library.tidying, library.duplicates
struct TidyingScreen: View {
    let tracker: Tracker
    let library: LibraryModel
    let open: (SeriesItem) -> Void
    @State private var suggestions: TidyingSuggestions?
    @State private var asked: LikelyDuplicate?
    @State private var isJoining = false
    /// One backup is enough for a visit.
    @State private var hasBackup = false
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette

    var body: some View {
        NavigationStack {
            ThemedList {
                if let suggestions {
                    if !suggestions.duplicates.isEmpty { duplicates(suggestions.duplicates) }
                    ForEach(suggestions.groups, id: \.title, content: group)
                }
            }
            .animation(.snappy, value: suggestions)
            .overlay {
                if suggestions?.duplicates.isEmpty == true, suggestions?.groups.isEmpty == true {
                    ContentUnavailableView(T.tidying.nothing, systemImage: "checkmark.circle", description: Text(T.tidying.nothingText))
                }
            }
            .confirmation($asked, { _ in T.tidying.joinQuestion }, message: T.tidying.joinText, button: T.tidying.join, action: join)
            .navigationTitle(T.tidying.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .tint(palette.link)
        .modifier(UndoBar(bottom: 8))
        .opaqueSheet()
        .task(id: library.revision) { await load() }
    }

    private func duplicates(_ pairs: [LikelyDuplicate]) -> some View {
        SwiftUI.Section(T.tidying.duplicates) {
            ForEach(pairs, id: \.first.id) { pair in
                VStack(alignment: .leading, spacing: Sizes.gap) {
                    series(pair.first)
                    series(pair.second)
                    HStack(spacing: 8) {
                        Button(T.tidying.join) { asked = pair }
                        Button(T.tidying.notTheSame) {
                            app.core.showErrors { try $0.dismissDuplicate(first: pair.first.id, second: pair.second.id) }
                            Task { await load() }
                        }
                    }
                    .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small).disabled(isJoining)
                }
            }
        }
    }

    private func group(_ group: TidyingGroup) -> some View {
        SwiftUI.Section {
            ForEach(group.changes, id: \.item.id) { change in
                VStack(alignment: .leading, spacing: Sizes.gap) {
                    series(change.item)
                    Button(group.button) { set([change]) }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
                }
            }
            if group.changes.count > 1 { Button(group.buttonForAll) { set(group.changes) } }
        } header: { Text(group.title).muted() } footer: { Text(group.text).muted() }
    }

    private func series(_ item: SeriesItem) -> some View {
        Button {
            dismiss()
            open(item)
        } label: {
            HStack(spacing: Sizes.gap) {
                Cover(url: item.cover, width: Sizes.cover, isMature: item.mature)
                VStack(alignment: .leading, spacing: Sizes.lines) {
                    Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    if let line = item.subtitle { Text(line).font(.footnote).muted() }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private func set(_ changes: [TrackingChange]) { library.set(changes.map { ($0.item, $0.tracking) }) }

    private func join(_ pair: LikelyDuplicate) {
        isJoining = true
        Task {
            defer { isJoining = false }
            do {
                try await app.core.runInBackground { [hasBackup] in
                    try $0.joinDuplicates(first: pair.first.id, second: pair.second.id, createsBackup: !hasBackup)
                }
                hasBackup = true
            } catch { error.core.tell() }
            app.librariesChanged()
            app.linksChanged()
            app.historyChanged()
        }
    }

    private func load() async {
        let found = try? await app.core.runInBackground { [tracker] core in core.logErrors { try $0.tidyingSuggestions(tracker: tracker.id) } }
        if let found, !Task.isCancelled { suggestions = found }
    }
}
