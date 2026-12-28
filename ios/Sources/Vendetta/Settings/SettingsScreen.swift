import SwiftUI
import VendettaCore

/// Everything that can be set, behind the tracker's icon.
// parity: settings.order, settings.search
struct SettingsSheet: View {
    @Environment(AppSettings.self) private var settings
    @State private var query = ""
    @State private var cachedSearchResults = Memoized<String, [SettingsSearchResult]>()
    @State private var sendProgress: SendProgress?
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                if query.trimmingCharacters(in: .whitespaces).isEmpty { menu } else { results }
            }
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: T.settings.searchSettings)
            .autocorrectionDisabled()
            .navigationDestination(for: SettingsSearchResult.self) { destination($0.screen, part: $0.part, row: $0.row) }
            .navigationTitle(T.settings.settings)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .modifier(UndoBar(bottom: 8))
        .task { await SendProgressBar.watch(app.core, tracker: nil) { progress in withAnimation { sendProgress = progress } } }
    }

    @ViewBuilder
    private var menu: some View {
        @Bindable var settings = settings
        if let sendProgress {
            SwiftUI.Section {
                NavigationLink { ActivityScreen() } label: {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(T.library.changesWaiting(Int(sendProgress.total - sendProgress.sent))).monospacedDigit()
                        SendProgressBar(progress: sendProgress)
                    }
                    .padding(.vertical, 4)
                }
            }
        }
        TrackerRows(done: { dismiss() })
        SwiftUI.Section {
            Toggle(isOn: $settings.options.isPrivate) {
                Label {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(T.settings.privateReading)
                        Text(T.settings.leavesNoHistoryAndNo).font(.caption).foregroundStyle(.secondary)
                    }
                } icon: { Image(systemName: "eye.slash.fill") }
                    .labelStyle(TileLabel(color: Color(hex: SettingsScreen.privacy.color())))
            }
        }
        ForEach(app.core.settingsMenu(), id: \.screens) { group in
            SwiftUI.Section(group.title ?? "") {
                ForEach(group.screens, id: \.self) { screen in
                    NavigationLink { destination(screen) } label: { Label(Texts.observed(screen.label()), systemImage: screen.symbol).labelStyle(TileLabel(screen)) }
                        .badge(screen == .sources ? app.extensionUpdates : 0)
                }
            }
        }
    }

    @ViewBuilder
    private var results: some View {
        let hits = cachedSearchResults.value(for: "\(settings.revision) \(ReaderSettings.shared.revision) \(query)") { app.core.logErrors { try $0.searchSettings(text: query, tracker: app.tracker?.id, lock: AppLock.authenticationName) } ?? [] }
        ForEach(hits, id: \.self) { hit in
            // By value: what is open stays open when a setting on it changes what is found, such as the language.
            NavigationLink(value: hit) {
                Label {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(hit.title)
                        if hit.title != hit.path { Text(hit.path).font(.caption).foregroundStyle(.secondary) }
                    }
                } icon: { Image(systemName: hit.screen.symbol) }
                    .labelStyle(TileLabel(hit.screen))
            }
        }
        if hits.isEmpty { ContentUnavailableView.search(text: query).listRowBackground(Color.clear) }
    }

    @ViewBuilder
    private func destination(_ screen: SettingsScreen, part: ReaderSettingsPage? = nil, row: String? = nil) -> some View {
        switch screen {
        case .tracker: if let tracker = app.tracker { TrackerScreen(id: tracker.id, row: row) { dismiss() } }
        case .notifications: NotificationSettings(row: row).navigationTitle(Texts.observed(screen.label())).navigationBarTitleDisplayMode(.inline)
        case .general, .appearance, .library, .privacy, .debug: if let page = screen.page() { form(.page(page), screen.label(), row) }
        case .reader: form(.reader(.all, usual: .automatic, part: part ?? .main), (part ?? .main).label(), row)
        case .sources: SourcesScreen()
        case .comments: CommentsSettings()
        case .downloads: DownloadsScreen(row: row)
        case .backup: BackupScreen(row: row)
        case .storage: StorageScreen()
        case .about: AboutScreen()
        }
    }
    private func form(_ kind: SettingsKind, _ title: String, _ row: String?) -> some View {
        SettingsForm(kind: kind, row: row).navigationTitle(Texts.observed(title)).navigationBarTitleDisplayMode(.inline)
    }
}

/// When iOS holds them back, nothing arrives, and it looks as if the app had forgotten it.
// parity: notifications.blocked
private struct NotificationSettings: View {
    let row: String?
    @State private var isBlocked = false
    @Environment(AppSettings.self) private var settings
    @Environment(\.scenePhase) private var phase

    var body: some View {
        let isOn = settings.notifiesNewChapters || settings.showsBadge
        SettingsForm(kind: .page(.notifications), row: row, first: {
            if isBlocked, isOn {
                SwiftUI.Section { Button(T.failures.systemSettings) { Browser.openSystemSettings() } } footer: { Text(T.notifications.notificationsAreTurnedOffFor) }
            }
        }, more: {})
        .task(id: [phase == .active, isOn]) { isBlocked = await Notifications.shared.isBlocked() }
    }
}

private extension SettingsScreen {
    var symbol: String {
        switch self {
        case .tracker: "books.vertical.fill"
        case .general: "gearshape.fill"
        case .appearance: "paintpalette.fill"
        case .library: "books.vertical.fill"
        case .reader: "book.fill"
        case .sources: "puzzlepiece.extension.fill"
        case .comments: "bubble.left.and.bubble.right.fill"
        case .downloads: "arrow.down.circle.fill"
        case .notifications: "bell.badge.fill"
        case .privacy: "hand.raised.fill"
        case .backup: "clock.arrow.circlepath"
        case .storage: "internaldrive.fill"
        case .debug: "ladybug.fill"
        case .about: "info"
        }
    }
}
