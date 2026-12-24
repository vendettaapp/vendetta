import SwiftUI
import VendettaCore

/// One tracker, with the bar that the reader arranged.
// parity: app.tabs, app.start, app.tab-bar
struct TrackerView: View {
    let tracker: Tracker
    @State private var tab: String
    @State private var known = Remembered<TabsKey, [BarTab]>()
    @Environment(\.palette) private var palette
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    init(tracker: Tracker) {
        self.tracker = tracker
        let tabs = Self.tabs(tracker, AppModel.shared?.core)
        let start: BarTab? = switch AppSettings.shared.start {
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
    private static func tabs(_ tracker: Tracker, _ core: Vendetta?) -> [BarTab] {
        ((try? core?.tabBar(tracker: tracker.id)) ?? []).filter(\.isShown)
    }

    var body: some View {
        @Bindable var app = app
        let tabs = known.value(for: TabsKey(tracker: tracker, settings: settings.changes, generation: app.generation)) { Self.tabs(tracker, app.core) }
        // Where series from outside open.
        let door = (tabs.first { $0.content == .library } ?? tabs.first)?.id
        bar(tabs, door: door)
            // When tabs trade places, the system mixes up their icons.
            .id(tabs.map(\.id))
            .fullScreenCover(item: $app.reading) { ReaderScreen(model: $0) }
            .overlay {
                if app.starting != nil {
                    ProgressView().controlSize(.large).padding(24).background(.regularMaterial, in: .rect(cornerRadius: 20, style: .continuous)).transition(.opacity)
                }
            }
            .animation(.snappy, value: app.starting)
            .modifier(SeriesMenuSheets())
            .modifier(UndoBar(bottom: 62))
            // The library may have taken the series and cleared `asked` by the time this runs.
            .onChange(of: app.asked, initial: true) { _, series in if series != nil, let door { tab = door } }
            .onChange(of: tabs.map(\.id)) { _, ids in if !ids.contains(tab), let first = ids.first { tab = first } }
            .alert(for: $app.startError)
            // parity: app.shortcuts
            .onChange(of: app.shortcut, initial: true) {
                guard let shortcut = app.shortcut else { return }
                app.shortcut = nil
                switch shortcut {
                case .search: if let search = tabs.first(where: { $0.content == .search }) { tab = search.id }
                case .library: if let door { tab = door }
                case .resume:
                    guard let last = (try? app.core.history(tracker: tracker.id, title: "", skip: 0, limit: 1))?.first else { return }
                    Task { if await !app.continueReading(last.item) { app.asked = last.item.id } }
                }
            }
    }

    @ViewBuilder private func bar(_ tabs: [BarTab], door: String?) -> some View {
        if #available(iOS 18, *) {
            TabView(selection: $tab) {
                ForEach(tabs, id: \.id) { tab in
                    // The system sets search apart at the end of the bar, on iOS 26 as a button of its own. That is only right when it is the last one.
                    Tab(tab.title, systemImage: symbol(tab.icon) ?? "square", value: tab.id, role: tab.content == .search && tab == tabs.last ? .apart : nil) { stack(tab, door) }
                }
            }
            .modifier(SmallWhileReading())
        } else {
            TabView(selection: $tab) {
                ForEach(tabs, id: \.id) { tab in
                    stack(tab, door).tabItem { Label(tab.title, systemImage: symbol(tab.icon) ?? "square") }.tag(tab.id)
                }
            }
        }
    }

    private func stack(_ tab: BarTab, _ door: String?) -> some View {
        @Bindable var app = app
        return Stack(tracker: tracker, asked: tab.id == door ? $app.asked : .constant(nil)) {
            switch tab.content {
            case .page(let page): PageScreen(tracker: tracker, ref: page, isRoot: true, name: tab.namesPage ? tab.title : nil)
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
    static var apart: TabRole { if #available(iOS 27, *) { .prominent } else { .search } }
}

/// The bar makes room when the page goes down, and comes back when it goes up.
private struct SmallWhileReading: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26, *) { content.tabBarMinimizeBehavior(.onScrollDown) } else { content }
    }
}
