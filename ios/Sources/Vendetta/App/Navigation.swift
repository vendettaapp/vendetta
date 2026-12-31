import Foundation
import SwiftUI
import VendettaCore

struct Route: Hashable {
    enum Screen {
        /// `preview` fills the header while the series loads.
        case series(id: String, preview: SeriesItem?, source: String?)
        case page(PageRef)
        case search(query: String, filters: [String: FilterValue])
        /// The series that a list leaves out.
        case hidden([SeriesItem])
        case history
        case releases
    }
    let id = UUID()
    let screen: Screen

    static func == (a: Route, b: Route) -> Bool { a.id == b.id }
    func hash(into hasher: inout Hasher) { hasher.combine(id) }
}

/// Carries out what plugins describe as data.
struct ActionHandler {
    var open: (Route.Screen) -> Void = { _ in }
    var openURL: (URL) -> Void = { _ in }
    var openSheet: (AppSheet) -> Void = { _ in }

    func callAsFunction(_ action: Action) {
        switch action {
        case .openSeries(let id): open(.series(id: id, preview: nil, source: nil))
        case .openPage(let page): open(.page(page))
        case .openSearch(let query, let filters): open(.search(query: query, filters: filters))
        case .openUrl(let url): web(url).map(openURL)
        case .share(let url): web(url).map(Browser.share)
        case .addTracker: openSheet(.trackers)
        case .openSources: openSheet(.sources)
        case .openMatureContentSetting: openSheet(.matureContentSetting)
        case .chooseCommentSeries(let provider, let series): openSheet(.commentSeries(provider: provider, series: series))
        }
    }
    private func web(_ address: String) -> URL? { URL(string: address).flatMap { ["http", "https"].contains($0.scheme?.lowercased()) ? $0 : nil } }
    func series(_ item: SeriesItem, from source: String) {
        open(.series(id: item.id, preview: item, source: source))
    }
}

extension EnvironmentValues {
    private struct PerformKey: EnvironmentKey {
        nonisolated(unsafe) static let defaultValue = MainActor.assumeIsolated { ActionHandler() }
    }
    private struct ZoomKey: EnvironmentKey {
        nonisolated static let defaultValue: Namespace.ID? = nil
    }
    var perform: ActionHandler {
        get { self[PerformKey.self] }
        set { self[PerformKey.self] = newValue }
    }
    /// Links covers to the series screen they open.
    var zoom: Namespace.ID? {
        get { self[ZoomKey.self] }
        set { self[ZoomKey.self] = newValue }
    }
}

enum AppSheet: Hashable, Identifiable {
    case trackers, backup, downloads, sources
    /// The general settings at the switch for it.
    case matureContentSetting
    /// The user's own.
    case files
    /// The settings of one, by its id.
    case server(String)
    /// The log for a computer with this address, which a link gave.
    case logServer(String)
    /// Which one a series is where the comments come from.
    case commentSeries(provider: String, series: String)
    var id: Self { self }
}

enum SearchRole { case hasField, opensResults, not }

struct Stack<Root: View>: View {
    let tracker: Tracker
    /// A series to open from outside.
    var requestedSeries: Binding<String?> = .constant(nil)
    /// What this one does when something outside asks to look for a title.
    var searching = SearchRole.not
    @ViewBuilder let root: Root
    @State private var path: [Route] = []
    @Namespace private var zoom
    @Environment(\.openURL) private var openURL
    @Environment(AppModel.self) private var app

    var body: some View {
        NavigationStack(path: $path) {
            root.navigationDestination(for: Route.self) { route in
                switch route.screen {
                case .series(let id, let preview, let source):
                    // A link can replace the page of one series by that of another, and SwiftUI would keep what the first has loaded.
                    SeriesScreen(tracker: tracker, id: id, preview: preview, app: app).id(id).modifier(ZoomTarget(id: source, namespace: zoom))
                case .history: HistoryScreen(tracker: tracker)
                case .releases: ReleasesScreen(tracker: tracker)
                case .page(let ref): PageScreen(tracker: tracker, ref: ref)
                case .search(let query, let filters):
                    ResultsScreen(tracker: tracker, query: query, filters: filters)
                case .hidden(let items): HiddenInListScreen(tracker: tracker, items: items)
                }
            }
        }
        .onChange(of: requestedSeries.wrappedValue, initial: true) {
            // Not in the tracker that is just leaving, which would take it from the next one.
            guard let series = requestedSeries.wrappedValue, app.tracker?.id == tracker.id else { return }
            path = [Route(screen: .series(id: series, preview: nil, source: nil))]
            requestedSeries.wrappedValue = nil
        }
        .onChange(of: app.requestedQuery, initial: true) { _, query in
            guard let query else { return }
            switch searching {
            // It takes the query itself, but has to be in front.
            case .hasField: path = []
            case .opensResults:
                path.append(Route(screen: .search(query: query, filters: [:])))
                app.requestedQuery = nil
            case .not: break
            }
        }
        .environment(\.perform, ActionHandler(open: push, openURL: { openURL($0) }, openSheet: { app.sheet = $0 }))
        .environment(\.zoom, zoom)
    }

    private func push(_ screen: Route.Screen) {
        // A text field that still has the focus would bring the keyboard back on return.
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        path.append(Route(screen: screen))
    }
}

private struct ZoomTarget: ViewModifier {
    let id: String?
    let namespace: Namespace.ID

    func body(content: Content) -> some View {
        if #available(iOS 18, *), let id {
            content.navigationTransition(.zoom(sourceID: id, in: namespace))
        } else {
            content
        }
    }
}

struct ZoomSource: ViewModifier {
    let id: String
    @Environment(\.zoom) private var zoom

    func body(content: Content) -> some View {
        if #available(iOS 18, *), let zoom {
            content.matchedTransitionSource(id: id, in: zoom)
        } else {
            content
        }
    }
}
