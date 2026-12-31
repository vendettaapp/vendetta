import Foundation
import Observation
import UIKit
import VendettaCore
import WebKit

/// Shows a library that is made up, to look around or to show the app. The core keeps it in a folder of its own, and nothing of the user's is opened meanwhile.
// parity: app.demo
nonisolated enum Demo {
    private static let enabledKey = "demo"
    static var isOn: Bool { UserDefaults.standard.bool(forKey: enabledKey) }
    /// What is kept outside of the core is kept twice.
    static func key(_ name: String) -> String { isOn ? "demo.\(name)" : name }

    static var folder: URL { URL.applicationSupportDirectory.appending(path: isOn ? "Demo" : "Vendetta") }

    static func setEnabled(_ isOn: Bool) {
        UserDefaults.standard.set(isOn, forKey: enabledKey)
        // Each one starts anew.
        guard isOn else { return }
        try? FileManager.default.removeItem(at: folder)
        for name in ["tracker", "backup.folder"] { UserDefaults.standard.removeObject(forKey: key(name)) }
    }
}

/// The app that is open: the user's own, or a demo.
@Observable
final class OpenLibrary {
    static let shared = OpenLibrary()
    /// Nil while it opens.
    private(set) var model: Result<AppModel, Error>?
    @ObservationIgnored private var openingTask: Task<Result<AppModel, Error>, Never>?
    /// Buttons can still be tapped while the settings slide away.
    @ObservationIgnored private var isExchanging = false

    /// The first caller starts the app. The others get the same one.
    func openLibrary() async -> Result<AppModel, Error> {
        let task = openingTask ?? Task { await AppModel.open() }
        openingTask = task
        let opened = await task.value
        if openingTask == task, model == nil { model = opened }
        return opened
    }

    /// After the library couldn't be opened. With `startsFresh`, it is moved aside first, and a new one gets the backup `restoring`. With `restoresPreUpdate`,
    /// the library from before the last update replaces it.
    func reopenLibrary(startsFresh: Bool = false, restoring: LocalBackup? = nil, restoresPreUpdate: Bool = false) async {
        let task = Task { () -> Result<AppModel, Error> in
            do {
                if startsFresh { try moveLibraryAside(dataDir: Demo.folder.path) }
                if restoresPreUpdate { try restorePreUpdateLibrary(dataDir: Demo.folder.path) }
            } catch { return .failure(error) }
            return await AppModel.open()
        }
        openingTask = task
        let opened = await task.value
        model = opened
        guard let restoring, case .success(let app) = opened else { return }
        do {
            let data = try await app.core.runInBackground { try $0.readLocalBackup(madeAt: restoring.createdAt) }
            _ = try await app.restore(data)
        } catch { error.core.tell() }
    }

    /// Exchanges the open library with one that was set aside. If that doesn't work, the same one opens again.
    // parity: backup.earlier-libraries
    func openSetAsideLibrary(_ setAsideAt: Int64) {
        guard let old = closeScreens() else { return }
        Task {
            defer { isExchanging = false }
            // The settings slide away first.
            try? await Task.sleep(for: .milliseconds(600))
            old.close()
            model = nil
            let exchange = Task { () -> CoreError? in
                do { try await old.core.runInBackground { try $0.openSetAsideLibrary(setAsideAt: setAsideAt) } } catch { return error.core }
                return nil
            }
            // Whatever else needs the library meanwhile waits for the new one.
            let task = Task {
                _ = await exchange.value
                return await AppModel.open()
            }
            openingTask = task
            model = await task.value
            await exchange.value?.tell()
        }
    }
    private func closeScreens() -> AppModel? {
        guard !isExchanging, case .success(let old)? = model else { return nil }
        isExchanging = true
        (old.activeReader, old.sheet, old.showsSettings) = (nil, nil, false)
        return old
    }

    func switchDemo() {
        guard let old = closeScreens() else { return }
        Task {
            defer { isExchanging = false }
            // The settings slide away first.
            try? await Task.sleep(for: .milliseconds(600))
            old.close()
            let (showsTouches, showsFrames) = (AppSettings.shared.showsTouches, AppSettings.shared.showsFrames)
            Demo.setEnabled(!Demo.isOn)
            (openingTask, model) = (nil, nil)
            _ = await openLibrary()
            // Screen recordings need it in both.
            (AppSettings.shared.showsTouches, AppSettings.shared.showsFrames) = (showsTouches, showsFrames)
        }
    }
}

/// A browser inside the app that saves no cookies. In Safari's own view, the page would show the account that is signed in there.
final class PrivateBrowser: UIViewController {
    private let webView: WKWebView
    private let url: URL

    static func screen(_ url: URL) -> UIViewController {
        let screen = UINavigationController(rootViewController: PrivateBrowser(url))
        screen.modalPresentationStyle = .fullScreen
        return screen
    }

    private init(_ url: URL) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        (self.url, webView) = (url, WKWebView(frame: .zero, configuration: configuration))
        super.init(nibName: nil, bundle: nil)
        title = url.host()
        navigationItem.leftBarButtonItem = UIBarButtonItem(systemItem: .close, primaryAction: UIAction { [weak self] _ in self?.dismiss(animated: true) })
    }
    required init?(coder: NSCoder) { nil }

    override func loadView() { view = webView }
    override func viewDidLoad() {
        super.viewDidLoad()
        webView.allowsBackForwardNavigationGestures = true
        webView.load(URLRequest(url: url))
    }
}
