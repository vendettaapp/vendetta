import SwiftUI
import VendettaCore

/// What the user changed in the last days, to look at and to take back.
// parity: settings.recent-changes
struct RecentChangesScreen: View {
    /// Nil while they load.
    @State private var changes: [RecentChange]?
    @Environment(AppModel.self) private var app
    @Environment(\.palette) private var palette

    var body: some View {
        let days = Dictionary(grouping: changes ?? []) { Calendar.current.startOfDay(for: date($0)) }
        let last = days.keys.min()
        ThemedList {
            ForEach(days.keys.sorted(by: >), id: \.self) { day in
                SwiftUI.Section { ForEach(days[day]!, id: \.id, content: row) } header: { Text(Dates.day(day)).muted() } footer: {
                    if day == last { Text(T.settings.recentChangesText).muted() }
                }
            }
        }
        .overlay {
            if changes?.isEmpty == true { ContentUnavailableView(T.settings.noChanges, systemImage: "clock.arrow.circlepath", description: Text(T.settings.recentChangesText)) }
        }
        .navigationTitle(T.settings.recentChanges)
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
    }

    private func row(_ change: RecentChange) -> some View {
        HStack(spacing: Sizes.gap) {
            VStack(alignment: .leading, spacing: Sizes.lines) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(change.label).font(.subheadline.weight(.semibold))
                    Text(date(change), format: .dateTime.hour().minute().locale(Texts.locale)).font(.caption).foregroundStyle(palette.muted)
                }
                if !change.detail.isEmpty { Text(change.detail).font(.footnote).foregroundStyle(palette.muted).lineLimit(3) }
            }
            Spacer(minLength: 0)
            if change.canUndo {
                Button(T.undo.undo) {
                    Task {
                        await app.undo(change)
                        await load()
                    }
                }
                .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
            } else {
                Text(T.settings.changedSince).font(.caption).foregroundStyle(palette.muted)
            }
        }
    }
    private func date(_ change: RecentChange) -> Date { Date(timeIntervalSince1970: TimeInterval(change.changedAt)) }
    private func load() async {
        do {
            let now = try await app.core.runInBackground { try $0.recentChanges() }
            withAnimation(changes == nil ? nil : .default) { changes = now }
        } catch { error.core.tell() }
    }
}
