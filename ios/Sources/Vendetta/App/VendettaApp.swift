import SwiftUI
import VendettaCore

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        Notifications.shared.start()
        // Long names get more room than short ones, so that five tabs of a series fit.
        UISegmentedControl.appearance().apportionsSegmentWidthsByContent = true
        return true
    }
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        Orientation.allowed
    }
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        AppModel.asks(options.shortcutItem)
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }
}

/// Only for what is picked from the app's icon while the app is open. SwiftUI does the rest.
final class SceneDelegate: NSObject, UIWindowSceneDelegate {
    func windowScene(_ scene: UIWindowScene, performActionFor item: UIApplicationShortcutItem) async -> Bool {
        AppModel.asks(item)
        return true
    }
}

@main
struct VendettaApp: App {
    @UIApplicationDelegateAdaptor private var delegate: AppDelegate

    var body: some Scene {
        WindowGroup {
            switch Opened.shared.model {
            case .success(let model)?:
                RootView().id(ObjectIdentifier(model)).environment(model).environment(AppSettings.shared)
                    .environment(\.locale, Texts.locale)
                    .onChange(of: Texts.locale, initial: true) { AppModel.Shortcut.offer() }
                    .environment(\.openURL, OpenURLAction { Browser.open($0) })
                    .onAppear {
                        AppLock.shared.start()
                        ExtensionHost.check()
                    }
                    .task { await model.greet() }
                    .task {
                        try? await model.updateTrackers(force: false)
                        await model.checkExtensions()
                    }
            case .failure(let error)?:
                ContentUnavailableView(T.app.vendettaCantOpenItsLibrary, systemImage: "externaldrive.badge.exclamationmark",
                                       description: Text(error.localizedDescription))
            // Looks like the launch screen, which it follows.
            case nil: Color(.systemBackground).ignoresSafeArea().task { _ = await Opened.shared.start() }
            }
        }
    }
}

struct RootView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase

    var body: some View {
        content.onChange(of: phase) { AppLock.shared.changed(to: phase) }
    }

    @ViewBuilder private var content: some View {
        @Bindable var app = app
        if let tracker = app.tracker {
            let palette = Palette(tracker: tracker, scheme: scheme)
            TrackerView(tracker: tracker)
                .id(tracker.id)
                // Not in the tracker's own view, so that they can slide away from the next one. They may have changed what there is to show.
                .sheet(isPresented: $app.showsSettings, onDismiss: { if app.tracker?.isBuiltIn == true { app.hidingChanged() } }) { SettingsSheet() }
                .sheet(item: $app.sheet, onDismiss: app.hidingChanged) { StartSheet(sheet: $0) }
                .greetings(app)
                .environment(\.palette, palette)
                .tint(palette.link)
                .environment(\.locale, Texts.locale)
                // `preferredColorScheme` doesn't get to sheets that are open already, such as the settings where the theme is picked.
                .onChange(of: palette.forcedScheme, initial: true) { _, scheme in
                    for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                        for window in scene.windows { window.overrideUserInterfaceStyle = scheme.map(UIUserInterfaceStyle.init) ?? .unspecified }
                    }
                }
                .alert(for: Binding(get: { app.library?.error }, set: { app.library?.error = $0 }))
                .onChange(of: phase, initial: true) {
                    if phase == .background { Notifications.shared.schedule() }
                    if phase == .active {
                        BackupFolder.run(app.core)
                        app.downloads.run()
                    }
                    if phase == .active, tracker.account != nil, AppSettings.shared.refreshesLibrary { Task { await app.library?.refresh() } }
                }
        }
    }
}
