import SwiftUI
import VendettaCore

/// Everything that can be set, behind the tracker's icon.
// parity: settings.order, settings.search
struct SettingsSheet: View {
    @Environment(AppSettings.self) private var settings
    @State private var query = ""
    @State private var known = Remembered<String, [SettingsHit]>()
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ThemedList {
                if query.trimmingCharacters(in: .whitespaces).isEmpty { menu } else { results }
            }
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: T.settings.searchSettings)
            .autocorrectionDisabled()
            .navigationDestination(for: SettingsHit.self) { destination($0.screen, row: $0.row) }
            .navigationTitle(T.settings.settings)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .modifier(UndoBar(bottom: 8))
    }

    @ViewBuilder
    private var menu: some View {
        @Bindable var settings = settings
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
                    NavigationLink { destination(screen) } label: { Label(Texts.said(screen.label()), systemImage: screen.symbol).labelStyle(TileLabel(screen)) }
                        .badge(screen == .sources ? app.extensionUpdates : 0)
                }
            }
        }
    }

    @ViewBuilder
    private var results: some View {
        let hits = known.value(for: "\(settings.changes) \(query)") { (try? app.core.searchSettings(text: query, tracker: app.tracker?.id, lock: AppLock.method)) ?? [] }
        ForEach(hits, id: \.self) { hit in
            // By value: what is open stays open when a setting on it changes what is found, such as the language.
            NavigationLink(value: hit) {
                Label {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(hit.title)
                        if hit.title != hit.place { Text(hit.place).font(.caption).foregroundStyle(.secondary) }
                    }
                } icon: { Image(systemName: hit.screen.symbol) }
                    .labelStyle(TileLabel(hit.screen))
            }
        }
        if hits.isEmpty { ContentUnavailableView.search(text: query).listRowBackground(Color.clear) }
    }

    @ViewBuilder
    private func destination(_ screen: SettingsScreen, row: String? = nil) -> some View {
        switch screen {
        case .tracker: if let tracker = app.tracker { TrackerScreen(id: tracker.id, row: row) { dismiss() } }
        case .general, .appearance, .library, .notifications, .privacy: if let page = screen.page() { form(.page(page), screen, row) }
        case .reader: form(.reader(series: nil, usual: .automatic), screen, row)
        case .sources: SourcesScreen(place: app.defaultPlace)
        case .comments: CommentsSettings()
        case .downloads: DownloadsScreen(row: row)
        case .backup: BackupScreen(row: row)
        case .storage: StorageSettings()
        case .about: AboutScreen()
        }
    }
    private func form(_ kind: SettingsKind, _ screen: SettingsScreen, _ row: String?) -> some View {
        SettingsForm(kind: kind, row: row).navigationTitle(Texts.said(screen.label())).navigationBarTitleDisplayMode(.inline)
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
        case .about: "info"
        }
    }
}
