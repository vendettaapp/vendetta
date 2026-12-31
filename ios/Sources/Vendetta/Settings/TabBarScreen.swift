import SwiftUI
import VendettaCore

/// Which tabs the bar at the bottom has, and in what order.
// parity: app.tab-bar
struct TabBarScreen: View {
    let tracker: Tracker
    @State private var error: CoreError?
    @State private var isResetting = false
    @State private var cachedTabs = Memoized<Int, [TabBarItem]>()
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings
    private static let maxTabs = 5

    var body: some View {
        let tabs = cachedTabs.value(for: settings.revision) { app.core.logErrors { try $0.tabBar(tracker: tracker.id) } ?? [] }
        let (shown, hidden) = (tabs.filter(\.isVisible), tabs.filter { !$0.isVisible })
        return ThemedList {
            SwiftUI.Section {
                ForEach(shown, id: \.id) { row($0).deleteDisabled(shown.count == 1) }
                    .onMove { from, to in
                        var ids = shown.map(\.id)
                        ids.move(fromOffsets: from, toOffset: to)
                        set(ids)
                    }
                    .onDelete { gone in set(shown.enumerated().filter { !gone.contains($0.offset) }.map(\.element.id)) }
            } header: { Text(T.tabBar.inTheBar).muted() } footer: {
                if shown.count == 1 { Text(T.tabBar.atLeastOneTabHasTo).muted() } else if shown.count == Self.maxTabs, !hidden.isEmpty { Text(T.tabBar.room(Self.maxTabs)).muted() }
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
                        .disabled(shown.count == Self.maxTabs)
                        .accessibilityLabel(T.common.addNamed(name: tab.title))
                    }
                }
            }
            SwiftUI.Section {
                Button(T.tabBar.resetTabBar, role: .destructive) { isResetting = true }
                    .confirmationDialog(T.tabBar.resetTabBar, isPresented: $isResetting, titleVisibility: .visible) { Button(T.common.reset, role: .destructive) { update { try app.core.resetTabBar(tracker: tracker.id) } } }
            }
        }
        .environment(\.editMode, .constant(.active))
        // Rows that come in later don't get their handles otherwise.
        .id(shown.count)
        .navigationTitle(T.tabBar.tabBar)
        .navigationBarTitleDisplayMode(.inline)
        .alert(for: $error)
    }

    private func row(_ tab: TabBarItem) -> some View {
        Label(tab.title, systemImage: symbol(tab.icon) ?? "square")
    }
    private func set(_ ids: [String]) { update { try app.core.setTabBar(tracker: tracker.id, shown: ids) } }
    private func update(_ change: () throws -> Void) {
        do { try change() } catch { self.error = error.core }
        settings.reload()
    }
}
