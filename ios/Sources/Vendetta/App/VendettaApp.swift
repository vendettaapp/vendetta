import SwiftUI
import VendettaCore

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        Logbook.start()
        Notifications.shared.start()
        // Long names get more room than short ones, so that five tabs of a series fit.
        UISegmentedControl.appearance().apportionsSegmentWidthsByContent = true
        return true
    }
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        Orientation.allowed
    }
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        AppModel.openWhenReady(options.shortcutItem?.type)
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }
}

/// Only for what is picked from the app's icon while the app is open. SwiftUI does the rest.
final class SceneDelegate: NSObject, UIWindowSceneDelegate {
    func windowScene(_ scene: UIWindowScene, performActionFor item: UIApplicationShortcutItem) async -> Bool {
        AppModel.openWhenReady(item.type)
        return true
    }
}

@main
struct VendettaApp: App {
    @UIApplicationDelegateAdaptor private var delegate: AppDelegate

    var body: some Scene {
        WindowGroup {
            Group { content }.onOpenURL { AppModel.openWhenReady($0.absoluteString) }
        }
    }

    @ViewBuilder private var content: some View {
        switch OpenLibrary.shared.model {
        case .success(let model)?:
            RootView().id(ObjectIdentifier(model)).environment(model).environment(AppSettings.shared)
                .environment(\.locale, Texts.locale)
                .environment(\.openURL, OpenURLAction { Browser.open($0) })
                .onAppear {
                    AppLock.shared.appeared()
                    ExtensionHost.runSelfTest()
                }
                .task {
                    await model.restoreOpenChapter()
                    await model.showStartupPrompts()
                }
                .task {
                    try? await model.updateTrackers(force: false)
                    await model.checkExtensions()
                }
        case .failure(let error)?:
            RecoveryScreen(reason: error.core.detail)
        case nil: OpeningScreen().task { _ = await OpenLibrary.shared.openLibrary() }
        }
    }
}

struct RootView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase
    @Environment(AppSettings.self) private var settings
    @State private var cachedPalette = Memoized<PaletteKey, Palette>()
    /// What the colors depend on.
    private struct PaletteKey: Equatable {
        let tracker: Tracker
        let scheme: ColorScheme
        let settings: Int
    }

    var body: some View {
        content
            .withLessMotion()
            .background { ShortcutsAndWidgetsUpdater() }
            .onChange(of: phase) { AppLock.shared.scenePhaseChanged(to: phase) }
            .onChange(of: AppSettings.shared.showsTouches, initial: true) { TouchIndicators.shared.isOn = $1 }
            .onChange(of: [AppSettings.shared.showsFrames, AppSettings.shared.logOptions.contains(.frames)], initial: true) { FrameMeter.shared.set(isShown: $1[0], isLogged: $1[1]) }
            .onChange(of: AppSettings.shared.logOptions.contains(.interface), initial: true) { if $1 { TouchIndicators.listen() } }
    }

    @ViewBuilder private var content: some View {
        @Bindable var app = app
        if let tracker = app.tracker {
            let palette = cachedPalette.value(for: PaletteKey(tracker: tracker, scheme: scheme, settings: settings.revision)) { Palette(tracker: tracker, scheme: scheme) }
            TrackerView(tracker: tracker)
                .id(tracker.id)
                // Not in the tracker's own view, so that they can slide away from the next one. They may have changed what there is to show.
                .sheet(isPresented: $app.showsSettings, onDismiss: { if app.tracker?.isBuiltIn == true { app.hidingChanged() } }) { SettingsSheet() }
                .sheet(item: $app.sheet, onDismiss: app.hidingChanged) { StartSheet(sheet: $0) }
                .startupPrompts(app)
                .environment(\.palette, palette)
                .tint(palette.link)
                .environment(\.locale, Texts.locale)
                // `preferredColorScheme` doesn't get to sheets that are open already, such as the settings where the theme is picked.
                .onChange(of: palette.forcedScheme, initial: true) { _, scheme in
                    for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                        for window in scene.windows { window.overrideUserInterfaceStyle = scheme.map(UIUserInterfaceStyle.init) ?? .unspecified }
                    }
                }
                .alert(for: Binding(get: { app.library?.actionError }, set: { app.library?.actionError = $0 }))
                .onChange(of: phase, initial: true) {
                    if phase == .background {
                        Notifications.shared.schedule()
                        Notifications.shared.updateBadge(app)
                        SigningExpiry.scheduleWarning()
                        Task {
                            await app.updateShortcuts()
                            await Widgets.update(app)
                        }
                        app.saveOpenChapter()
                    }
                    if phase == .active {
                        BackupFolder.createBackupIfDue(app.core)
                        app.downloads.run("the app was opened")
                        Task { await Notifications.shared.dropPlanned(app) }
                    }
                    if phase == .active, tracker.account != nil, AppSettings.shared.refreshesLibrary { Task { await app.library?.refresh() } }
                }
        }
    }
}

/// Keeps what holding the app's icon offers and widgets up to date. A lock or a category that hides something counts at once.
private struct ShortcutsAndWidgetsUpdater: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let state = [app.tracker?.id ?? "", Texts.locale.identifier, "\(AppSettings.shared.revision) \(app.library?.revision ?? 0) \(app.historyRevision)"]
        Color.clear.task(id: state) {
            await app.updateShortcuts()
            await Widgets.update(app)
        }
    }
}
