import SwiftUI
import VendettaCore

/// What there is to read from. Extensions run on this device; servers and the user's own files are extras.
// parity: sources.list
// parity: sources.tracker
struct SourcesScreen: View {
    /// Of the server that has them, which is behind the one for this device.
    var id: String?
    @Environment(AppModel.self) private var app
    @State private var sources: [ReadingSource]?
    @State private var problems: [SourceProblem] = []
    @Environment(AppSettings.self) private var settings
    @State private var error: CoreError?
    @State private var isDisconnecting = false
    /// A source whose series should move elsewhere.
    @State private var problemToMigrate: SourceProblem?

    private var server: SourceServer? { app.servers.first { $0.id == id } }
    /// Also one that isn't connected anymore.
    private var known: SourceServer? { server ?? id.flatMap { try? app.core.server(id: $0) } }
    private var place: SourceBackend { known?.kind.sourceBackend() ?? .device }
    private var isReady: Bool { id == nil ? app.canRunExtensions : server != nil }

    var body: some View {
        @Bindable var settings = settings
        ThemedList {
            if let server { connected(server) } else if let known { ConnectServer(server: known) }
            if isReady, place == .mediaServer {
                SourceProblems(place: place, problems: problems, changed: load)
            } else if isReady {
                SwiftUI.Section {
                    NavigationLink { ExtensionsScreen(place: place) } label: { Label(T.sources.getSources, systemImage: "puzzlepiece.extension.fill").labelStyle(TileLabel(color: .orange)) }
                        .badge(place == app.defaultBackend ? app.extensionUpdates : 0)
                    NavigationLink { ExtensionRepositoriesScreen(place: place) } label: { Label(T.sources.sourceRepositories, systemImage: "shippingbox.fill").labelStyle(TileLabel(color: .brown)) }
                } footer: {
                    if sources?.isEmpty == true { Text(T.sources.addARepositoryThenGet).muted() }
                }
                SourceProblems(place: place, problems: problems, changed: load, move: sources?.isEmpty == false ? { problemToMigrate = $0 } : nil)
                list
                if place == app.defaultBackend, let sources, !sources.isEmpty, let tracker = app.tracker {
                    SwiftUI.Section {
                        Toggle(T.settings.linkSourcesAutomatically, isOn: $settings.options.linksSourcesAutomatically)
                    } footer: {
                        Text(T.settings.linkSourcesAutomaticallyText).muted()
                    }
                    // Both are for the series of the library.
                    if app.library?.entries.isEmpty == false { SwiftUI.Section {
                        NavigationLink { FindSourcesScreen(tracker: tracker) } label: {
                            Label(T.finding.findSources, systemImage: "sparkle.magnifyingglass").labelStyle(TileLabel(color: .blue))
                        }
                        NavigationLink { MigrateSeriesScreen(sources: migrationTargets(sources), tracker: tracker) } label: {
                            Label(T.sources.moveSeries, systemImage: "arrow.left.arrow.right").labelStyle(TileLabel(color: .green))
                        }
                    } footer: {
                        Text(T.sources.linksEverythingYouReadWith).muted()
                    } }
                }
                if place == app.defaultBackend {
                    SwiftUI.Section(T.sources.sourceUpdates) {
                        Toggle(T.sources.lookForUpdatesDaily, isOn: $settings.options.checksExtensionUpdates)
                        Toggle(T.sources.installThemAutomatically, isOn: $settings.options.updatesExtensionsAutomatically).disabled(!settings.checksExtensionUpdates)
                    }
                }
            }
            if place == .device {
                SwiftUI.Section {
                    Picker(T.sources.encryptedLookup, selection: $settings.options.dnsProvider) {
                        ForEach([DnsProvider.system, .cloudflare, .google, .quad9], id: \.self) { Text(Texts.observed($0.label())).tag($0) }
                    }
                } footer: { Text(Texts.joinSentences(T.sources.encryptedLookupText, T.sources.encryptedLookupHome)).muted() }
                SwiftUI.Section {
                    NavigationLink { LocalFilesScreen() } label: {
                        LabeledContent { if !app.files.all.isEmpty { Text(T.counts.series(app.files.all.count)) } } label: { Label(T.files.files, systemImage: "folder.fill").labelStyle(TileLabel(color: .blue)) }
                    }
                    ForEach(app.servers, id: \.id) { server in
                        NavigationLink { SourcesScreen(id: server.id) } label: { Label(server.name, systemImage: server.kind.symbol).labelStyle(TileLabel(color: server.kind.color)) }
                    }
                    NavigationLink { ServerScreen() } label: { Label(T.servers.addServer, systemImage: "plus").labelStyle(TileLabel(color: .gray)) }
                } header: {
                    Text(T.files.yourOwn).muted()
                } footer: {
                    Text(T.files.yourOwnText).muted()
                }
            }
        }
        .navigationTitle(known?.name ?? T.sources.readingSources)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await load() }
        .navigationDestination(item: $problemToMigrate) { problem in
            // Sources as a tracker see the series of all.
            if let sources, let tracker = app.trackers.first(where: \.isBuiltIn) { MigrateSeriesScreen(sources: migrationTargets(sources), tracker: tracker, start: problem.source) }
        }
        .onChange(of: server) { if id != nil { (sources, problems) = (nil, []) } }
        // Also when coming back, as extensions may have changed meanwhile.
        .task(id: server) { await load() }
        .alert(for: $error)
    }

    private func migrationTargets(_ sources: [ReadingSource]) -> [ReadingSource] { settings.pinnedFirst(sources.filter { SourceLanguages.shows($0.language) }) }
    private func connected(_ server: SourceServer) -> some View {
        SwiftUI.Section(T.sources.server) {
            LabeledContent(T.sources.address, value: displayUrl(url: server.url))
            if let away = server.remoteUrl { LabeledContent(T.servers.awayAddress, value: displayUrl(url: away)) }
            if let user = server.userName { LabeledContent(T.sources.user, value: user) }
            NavigationLink(T.servers.editServer) { ServerScreen(server: server) }
            Button(T.sources.disconnect, role: .destructive) { isDisconnecting = true }
                .confirmationDialog(T.sources.disconnectTheServer, isPresented: $isDisconnecting, titleVisibility: .visible) {
                    Button(T.sources.disconnect, role: .destructive) {
                        do { try app.disconnect(server.id) } catch { self.error = error.core }
                    }
                } message: {
                    Text(T.sources.linkedSeriesStayLinkedFor)
                }
        }
    }

    @ViewBuilder
    private var list: some View {
        @Bindable var settings = settings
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
                    NavigationLink { SourceTestScreen(place: place) } label: { Label(T.health.testSources, systemImage: "gauge.with.needle").labelStyle(TileLabel(color: .green)) }
                    if shown.contains(where: { settings.pinnedSources.contains($0.id) }) { Toggle(T.sources.searchOnlyPinned, isOn: $settings.options.searchesPinnedOnly) }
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
            if isPinned { Image(systemName: "pin.fill").font(.caption).muted().accessibilityLabel(T.sources.pinned) }
            if isOff { Text(T.sources.isOff).muted() }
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
        .contextMenu {
            pin; turn
            if source.backend == .device { Button(T.reader.openWebsite, systemImage: "safari") { openWebsite(source) } }
        }
    }

    private func openWebsite(_ source: ReadingSource) {
        Task {
            do { if let site = try await app.core.sourceWebsite(place: source.backend, source: source.id).flatMap(URL.init(string:)) { SourceWebsite.open(site) } } catch { self.error = error.core }
        }
    }

    private func load() async {
        guard isReady else { return }
        do {
            sources = try await app.core.readingSources(place: place)
            problems = try await app.core.sourceProblems(place: place).filter { place != .mediaServer || $0.source == id }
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

    private var subtitle: String {
        let language = SourceLanguages.name(source.language)
        return switch source.backend {
        case .device: language
        case .server: T.sources.onServer(language: language)
        case .localFiles: T.servers.onThisDevice
        case .mediaServer: T.servers.onYourServer
        }
    }

    var body: some View {
        HStack(spacing: 12) {
            Group {
                if source.backend == .localFiles {
                    Image(systemName: "folder.fill").font(.system(size: 15, weight: .medium)).foregroundStyle(.white).frame(width: 34, height: 34).background(.blue)
                } else {
                    RemoteImage(source.icon, size: 34).frame(width: 34, height: 34)
                }
            }
            .clipShape(.rect(cornerRadius: 8, style: .continuous))
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                Text(source.name)
                Text(subtitle).font(.caption).muted()
            }
        }
    }
}
