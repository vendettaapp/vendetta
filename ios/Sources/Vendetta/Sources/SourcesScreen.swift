import SwiftUI
import VendettaCore

/// What there is to read from. Extensions run on this device; a server that runs them is an extra.
// parity: sources.list
// parity: sources.tracker
struct SourcesScreen: View {
    let place: SourcePlace
    @Environment(AppModel.self) private var app
    @State private var sources: [ReadingSource]?
    @State private var problems: [SourceProblem] = []
    @Environment(AppSettings.self) private var settings
    @State private var error: CoreError?
    @State private var isDisconnecting = false

    private var isReady: Bool { place == .device || app.sourceServer != nil }

    var body: some View {
        @Bindable var settings = settings
        ThemedList {
            if place == .server {
                if let server = app.sourceServer { connected(server) } else { ConnectServer() }
            }
            if isReady {
                SwiftUI.Section {
                    NavigationLink { ExtensionsScreen(place: place) } label: { Label(T.sources.getSources, systemImage: "puzzlepiece.extension.fill").labelStyle(TileLabel(color: .orange)) }
                        .badge(place == app.defaultPlace ? app.extensionUpdates : 0)
                    NavigationLink { ExtensionRepositoriesScreen(place: place) } label: { Label(T.sources.sourceRepositories, systemImage: "shippingbox.fill").labelStyle(TileLabel(color: .brown)) }
                } footer: {
                    if sources?.isEmpty == true { Text(T.sources.addARepositoryThenGet) }
                }
                SourceProblems(place: place, problems: problems, changed: load)
                list
                if place == app.defaultPlace, let sources, !sources.isEmpty, let tracker = app.tracker {
                    SwiftUI.Section {
                        NavigationLink { MoveSeriesScreen(sources: settings.pinnedFirst(sources.filter { SourceLanguages.shows($0.language) }), tracker: tracker) } label: {
                            Label(T.sources.moveSeries, systemImage: "arrow.left.arrow.right").labelStyle(TileLabel(color: .green))
                        }
                    } footer: {
                        Text(T.sources.linksEverythingYouReadWith)
                    }
                }
                if place == app.defaultPlace {
                    SwiftUI.Section(T.sources.sourceUpdates) {
                        Toggle(T.sources.lookForUpdatesDaily, isOn: $settings.options.checksExtensions)
                        Toggle(T.sources.installThemAutomatically, isOn: $settings.options.updatesExtensions).disabled(!settings.checksExtensions)
                    }
                }
            }
            if place == .device {
                SwiftUI.Section {
                    NavigationLink { SourcesScreen(place: .server) } label: {
                        LabeledContent { Text(app.sourceServer == nil ? T.common.off : T.common.on) } label: { Label(T.sources.suwayomiServer, systemImage: "server.rack").labelStyle(TileLabel(color: .gray)) }
                    }
                } footer: {
                    Text(T.sources.optionalIfYouAlreadyHave)
                }
            }
        }
        .navigationTitle(place == .device ? T.sources.readingSources : T.sources.suwayomiServer)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await load() }
        .onChange(of: app.sourceServer) { if place == .server { sources = nil } }
        // Also when coming back, as extensions may have changed meanwhile.
        .task(id: app.sourceServer) { await load() }
        .alert(for: $error)
    }

    private func connected(_ server: SourceServer) -> some View {
        SwiftUI.Section(T.sources.server) {
            LabeledContent(T.sources.address, value: server.url.replacing(/^https?:\/\//, with: ""))
            if let user = server.user { LabeledContent(T.sources.user, value: user) }
            Button(T.sources.disconnect, role: .destructive) { isDisconnecting = true }
                .confirmationDialog(T.sources.disconnectTheServer, isPresented: $isDisconnecting, titleVisibility: .visible) {
                    Button(T.sources.disconnect, role: .destructive) {
                        do { try app.disconnectSources() } catch { self.error = error.core }
                    }
                } message: {
                    Text(T.sources.linkedSeriesStayLinkedFor)
                }
        }
    }

    @ViewBuilder
    private var list: some View {
        if let sources {
            if !sources.isEmpty {
                SwiftUI.Section(T.sources.sources) {
                    let shown = sources.filter { SourceLanguages.shows($0.language) }
                    ForEach(settings.pinnedFirst(shown), id: \.id, content: row)
                    NavigationLink {
                        LanguagesScreen(all: Set(sources.map(\.language)).subtracting(["all"]))
                    } label: {
                        LabeledContent {
                            if shown.count < sources.count { Text(T.sources.hiddenCount(sources.count - shown.count)) }
                        } label: { Label(T.sources.languages, systemImage: "globe").labelStyle(TileLabel(color: .blue)) }
                    }
                }
            }
        } else {
            ProgressView().frame(maxWidth: .infinity)
        }
    }

    private func row(_ source: ReadingSource) -> some View {
        let isPinned = settings.pinnedSources.contains(source.id)
        let isOff = settings.hiddenSources.contains(source.id)
        let label = HStack {
            SourceLabel(source: source).opacity(isOff ? 0.45 : 1)
            Spacer(minLength: 0)
            if isPinned { Image(systemName: "pin.fill").font(.caption).foregroundStyle(.secondary).accessibilityLabel(T.sources.pinned) }
            if isOff { Text(T.sources.isOff).foregroundStyle(.secondary) }
        }
        let pin = Button(isPinned ? T.sources.unpin : T.sources.pin, systemImage: isPinned ? "pin.slash" : "pin") {
            withAnimation { settings.pinnedSources.toggle(source.id) }
        }
        let turn = Button(isOff ? T.sources.turnOn : T.sources.turnOff, systemImage: isOff ? "eye" : "eye.slash") { withAnimation { settings.hiddenSources.toggle(source.id) } }
        return Group {
            if source.hasSettings { NavigationLink { SourceSettingsScreen(source: source) } label: { label } } else { label }
        }
        .swipeActions(edge: .leading) { pin.tint(.orange) }
        .swipeActions { turn.tint(.gray) }
        .contextMenu { pin; turn }
    }

    private func load() async {
        guard isReady else { return }
        do {
            sources = try await app.core.readingSources(place: place)
            problems = try await app.core.sourceProblems(place: place)
        } catch {
            if !error.isCancellation {
                self.error = error.core
                sources = sources ?? []
            }
        }
    }
}

struct SourceLabel: View {
    let source: ReadingSource

    var body: some View {
        HStack(spacing: 12) {
            RemoteImage(source.icon, size: 34).frame(width: 34, height: 34).clipShape(.rect(cornerRadius: 8, style: .continuous))
            VStack(alignment: .leading, spacing: 1) {
                Text(source.name)
                Text(source.place == .server ? T.sources.onServer(language: SourceLanguages.name(source.language)) : SourceLanguages.name(source.language)).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}
