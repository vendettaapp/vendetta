import SwiftUI
import VendettaCore

/// Which tabs the bar at the bottom has, and in what order.
// parity: app.tab-bar
struct TabBarScreen: View {
    let tracker: Tracker
    @State private var error: CoreError?
    @State private var known = Remembered<Int, [BarTab]>()
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    private static let most = 5

    var body: some View {
        let tabs = known.value(for: settings.changes) { (try? app.core.tabBar(tracker: tracker.id)) ?? [] }
        let (shown, hidden) = (tabs.filter(\.isShown), tabs.filter { !$0.isShown })
        return ThemedList {
            SwiftUI.Section {
                ForEach(shown, id: \.id) { row($0).deleteDisabled(shown.count == 1) }
                    .onMove { from, to in
                        var ids = shown.map(\.id)
                        ids.move(fromOffsets: from, toOffset: to)
                        set(ids)
                    }
                    .onDelete { gone in set(shown.enumerated().filter { !gone.contains($0.offset) }.map(\.element.id)) }
            } header: { Text(T.tabBar.inTheBar) } footer: {
                if shown.count == Self.most, !hidden.isEmpty { Text(T.tabBar.room(Self.most)) }
            }
            if !hidden.isEmpty {
                SwiftUI.Section(T.common.more) {
                    ForEach(hidden, id: \.id) { tab in
                        Button { set(shown.map(\.id) + [tab.id]) } label: {
                            HStack(spacing: 14) {
                                Image(systemName: "plus.circle.fill").symbolRenderingMode(.multicolor).font(.title3)
                                row(tab)
                            }
                        }
                        .foregroundStyle(.primary)
                        .disabled(shown.count == Self.most)
                        .accessibilityLabel(T.common.addNamed(name: tab.title))
                    }
                }
            }
            SwiftUI.Section {
                Button(T.tabBar.resetTabBar, role: .destructive) { attempt { try app.core.resetTabBar(tracker: tracker.id) } }
            }
        }
        .environment(\.editMode, .constant(.active))
        // Rows that come in later don't get their handles otherwise.
        .id(shown.count)
        .navigationTitle(T.tabBar.tabBar)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
    }

    private func row(_ tab: BarTab) -> some View {
        Label(tab.title, systemImage: symbol(tab.icon) ?? "square")
    }
    private func set(_ ids: [String]) { attempt { try app.core.setTabBar(tracker: tracker.id, shown: ids) } }
    private func attempt(_ change: () throws -> Void) {
        do { try change() } catch { self.error = error.core }
        settings.reload()
    }
}
