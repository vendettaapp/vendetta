import SwiftUI
import VendettaCore

/// One tracker, with the bar that the user arranged.
// parity: app.tabs, app.start, app.tab-bar
struct TrackerView: View {
    let tracker: Tracker
    @State private var tab: String
    @State private var cachedTabs = Memoized<TabsKey, [TabBarItem]>()
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    init(tracker: Tracker) {
        self.tracker = tracker
        let tabs = Self.tabs(tracker, AppModel.shared?.core)
        let start: TabBarItem? = switch AppSettings.shared.startTab {
        case .library: tabs.first { $0.content == .library }
        case .search: tabs.first { $0.content == .search }
        case .first: nil
        }
        _tab = State(initialValue: (start ?? tabs.first)?.id ?? "")
    }

    /// What the core's answer depends on.
    private struct TabsKey: Equatable {
        let tracker: Tracker
        let settings, generation: Int
    }
    private static func tabs(_ tracker: Tracker, _ core: Vendetta?) -> [TabBarItem] {
        ((try? core?.tabBar(tracker: tracker.id)) ?? []).filter(\.isVisible)
    }

    var body: some View {
        @Bindable var app = app
        let tabs = cachedTabs.value(for: TabsKey(tracker: tracker, settings: settings.revision, generation: app.contentRevision)) { Self.tabs(tracker, app.core) }
        // Where series from outside open.
        let door = (tabs.first { $0.content == .library } ?? tabs.first)?.id
        tabBar(tabs, door: door)
            // When tabs trade places, the system mixes up their icons.
            .id(tabs.map(\.id))
            .fullScreenCover(item: $app.activeReader) { ReaderScreen(model: $0) }
            .overlay {
                if app.openingItem != nil {
                    ProgressView().controlSize(.large).padding(24).background(.regularMaterial, in: .rect(cornerRadius: 20, style: .continuous)).transition(.opacity)
                }
            }
            .animation(.snappy, value: app.openingItem)
            .modifier(SeriesMenuSheets())
            .modifier(UndoBar(bottom: 62))
            // The library may have taken the series and cleared `asked` by the time this runs.
            .onChange(of: app.requestedSeries, initial: true) { _, series in if series != nil, let door { tab = door } }
            .onChange(of: tabs.map(\.id)) { _, ids in if !ids.contains(tab), let first = ids.first { tab = first } }
            .alert(for: $app.startError)
            .onChange(of: app.requestedTab, initial: true) {
                guard let asked = app.requestedTab else { return }
                app.requestedTab = nil
                if let found = tabs.first(where: { $0.content == asked })?.id ?? door { tab = found }
            }
    }

    @ViewBuilder private func tabBar(_ tabs: [TabBarItem], door: String?) -> some View {
        if #available(iOS 18, *) {
            TabView(selection: $tab) {
                ForEach(tabs, id: \.id) { tab in
                    // The system sets search apart at the end of the bar, on iOS 26 as a button of its own. That is only right when it is the last one.
                    Tab(tab.title, systemImage: symbol(tab.icon) ?? "square", value: tab.id, role: tab.content == .search && tab == tabs.last ? .separateRole : nil) { tabStack(tab, door, tabs) }
                }
            }
            .modifier(MinimizesWhileScrolling())
        } else {
            TabView(selection: $tab) {
                ForEach(tabs, id: \.id) { tab in
                    tabStack(tab, door, tabs).tabItem { Label(tab.title, systemImage: symbol(tab.icon) ?? "square") }.tag(tab.id)
                }
            }
        }
    }

    private func tabStack(_ tab: TabBarItem, _ door: String?, _ tabs: [TabBarItem]) -> some View {
        @Bindable var app = app
        // Search can be left out of the bar. What it finds still has a place then.
        let searching: SearchRole = tab.content == .search ? .hasField : tab.id == door && !tabs.contains { $0.content == .search } ? .opensResults : .not
        return Stack(tracker: tracker, requestedSeries: tab.id == door ? $app.requestedSeries : .constant(nil), searching: searching) {
            switch tab.content {
            case .page(let page): PageScreen(tracker: tracker, ref: page, isRoot: true, name: tab.isPageTitle ? tab.title : nil)
            case .library: LibraryScreen(tracker: tracker)
            case .search: SearchScreen(tracker: tracker)
            case .history: HistoryScreen(tracker: tracker, isRoot: true)
            case .downloads: DownloadsTab(tracker: tracker)
            }
        }
    }
}

@available(iOS 18, *)
private extension TabRole {
    /// From iOS 27 on, search only stands apart where choosing it also opens the keyboard.
    static var separateRole: TabRole { if #available(iOS 27, *) { .prominent } else { .search } }
}

/// The bar makes room when the page goes down, and comes back when it goes up.
private struct MinimizesWhileScrolling: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26, *) { content.tabBarMinimizeBehavior(.onScrollDown) } else { content }
    }
}
