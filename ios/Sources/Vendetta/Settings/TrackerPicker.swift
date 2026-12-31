import SwiftUI
import VendettaCore

/// What the first page of the app offers while there is nothing to show: a tracker, or sources to go without one.
// parity: app.welcome
struct StartSheet: View {
    let sheet: AppSheet
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Group {
                switch sheet {
                case .trackers: MoreTrackersScreen()
                case .backup: BackupScreen()
                case .downloads: DownloadsScreen()
                case .sources: SourcesScreen()
                case .matureContentSetting:
                    SettingsForm(kind: .page(.general), row: "matureContent")
                        .navigationTitle(Texts.observed(SettingsScreen.general.label())).navigationBarTitleDisplayMode(.inline)
                case .files: LocalFilesScreen()
                case .server(let id): SourcesScreen(id: id)
                case .logServer(let address): LogServerScreen(suggestedAddress: address)
                case .commentSeries(let provider, let series): CommentSeriesScreen(provider: provider, series: series)
                }
            }
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(T.common.done) { dismiss() } } }
        }
        .modifier(UndoBar(bottom: 8))
        // A series opens below it.
        .onChange(of: app.requestedSeries) { _, series in if series != nil { dismiss() } }
    }
}

/// The current tracker's icon. Opens the settings, and the other trackers when it is held.
// parity: app.switch-tracker
struct TrackerButton: View {
    let tracker: Tracker
    @Environment(AppModel.self) private var app
    @Environment(AppSettings.self) private var settings

    var body: some View {
        Menu {
            Picker(T.trackers.tracker, selection: Binding(get: { tracker.id }, set: { id in app.trackers.first { $0.id == id }.map(app.crossfade) })) {
                ForEach(app.trackers, id: \.id) { other in
                    Label { Text(other.name) } icon: { MenuIcon(path: other.iconPath) }.tag(other.id)
                }
            }
            .pickerStyle(.inline)
            Button(T.trackers.addATracker, systemImage: "plus") { app.sheet = .trackers }
            // No mark at the icon itself: there it would look like news from the tracker.
            if app.extensionUpdates > 0 { Button(T.trackers.sourceUpdatesAvailable, systemImage: "arrow.down.circle") { app.sheet = .sources } }
        } label: {
            TrackerIcon(path: tracker.iconPath, size: 30)
                .overlay(alignment: .bottomTrailing) {
                    if settings.isPrivate {
                        Image(systemName: "eye.slash.fill").font(.system(size: 9, weight: .bold)).foregroundStyle(.white)
                            .frame(width: 18, height: 18).background(Color(hex: SettingsScreen.privacy.color()) ?? .indigo, in: .circle).offset(x: 5, y: 5)
                    }
                }
        } primaryAction: { app.showsSettings = true }
            .accessibilityLabel(T.trackers.settings)
            .accessibilityValue(settings.isPrivate ? T.trackers.privateReadingIsOn : "")
    }
}

/// Always in the same corner. The other one is for what a screen does.
// parity: app.icon
struct TrackerToolbarItem: ToolbarContent {
    let tracker: Tracker
    /// Stands next to the icon.
    var title: String?
    @Environment(\.palette) private var palette
    @Environment(\.verticalBarEdge) private var verticalBarEdge

    var body: some ToolbarContent {
        // The icon has its own shape, so it doesn't need a glass button around it.
        if #available(iOS 26, *) {
            ToolbarItem(placement: .topBarLeading) { content }.sharedBackgroundVisibility(.hidden).fitsVerticalBar()
        } else {
            ToolbarItem(placement: .topBarLeading) { content }
        }
    }

    private var content: some View {
        HStack(spacing: 4) {
            TrackerButton(tracker: tracker)
            if let title, verticalBarEdge == nil {
                Text(title).font(.headline).foregroundStyle(palette.bar == nil ? palette.text : palette.onBar).lineLimit(1).fixedSize()
                    .allowsHitTesting(false).accessibilityAddTraits(.isHeader)
            }
        }
    }
}

/// The trackers that were added, to switch between, and the way to more.
struct TrackerRows: View {
    let done: () -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        SwiftUI.Section {
            ForEach(app.trackers, id: \.id) { tracker in
                NavigationLink { TrackerScreen(id: tracker.id, done: done) } label: {
                    LabelValueLayout(spacing: Sizes.gap) {
                        TrackerIcon(path: tracker.iconPath, size: 40)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(tracker.name).font(.headline)
                            if tracker.canLogin { Text(tracker.account?.name ?? T.trackers.notSignedIn).font(.caption).muted() }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        // With only one there is nothing to tell apart.
                        if app.trackers.count > 1, tracker.id == app.tracker?.id { Text(T.trackers.inUse).font(.subheadline).muted() }
                    }
                }
            }
            NavigationLink { MoreTrackersScreen() } label: { Label(T.trackers.addATracker, systemImage: "plus").foregroundStyle(.tint) }
        } header: { Text(T.trackers.trackers).muted() } footer: { Text(T.settingsMenu.tapOneForItsOwn).muted() }
    }
}
