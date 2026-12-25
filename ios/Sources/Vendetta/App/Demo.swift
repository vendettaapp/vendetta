import Foundation
import Observation
import UIKit
import WebKit

/// Shows a library that is made up, to look around or to show the app. The core keeps it in a folder of its own, and nothing of the reader's is opened meanwhile.
// parity: app.demo
nonisolated enum Demo {
    private static let on = "demo"
    static var isOn: Bool { UserDefaults.standard.bool(forKey: on) }
    /// What is kept outside of the core is kept twice.
    static func key(_ name: String) -> String { isOn ? "demo.\(name)" : name }

    static var folder: URL { URL.applicationSupportDirectory.appending(path: isOn ? "Demo" : "Vendetta") }

    static func set(_ isOn: Bool) {
        UserDefaults.standard.set(isOn, forKey: on)
        // Each one starts anew.
        guard isOn else { return }
        try? FileManager.default.removeItem(at: folder)
        for name in ["tracker", "backup.folder"] { UserDefaults.standard.removeObject(forKey: key(name)) }
    }
}

/// The app that is open: the reader's own, or a demo.
@Observable
final class Opened {
    static let shared = Opened()
    /// Nil while it opens.
    private(set) var model: Result<AppModel, Error>?
    @ObservationIgnored private var starting: Task<Result<AppModel, Error>, Never>?

    /// Whoever needs the app first starts it. The others get the same one.
    func start() async -> Result<AppModel, Error> {
        let task = starting ?? Task { await AppModel.open() }
        starting = task
        let opened = await task.value
        if starting == task, model == nil { model = opened }
        return opened
    }

    func switchDemo() {
        guard case .success(let old)? = model else { return }
        (old.reading, old.sheet, old.showsSettings) = (nil, nil, false)
        Task {
            // The settings slide away first.
            try? await Task.sleep(for: .milliseconds(600))
            old.downloads.stop()
            Demo.set(!Demo.isOn)
            (starting, model) = (nil, nil)
            _ = await start()
        }
    }
}

/// A website that doesn't know the reader: Safari's own would show who is signed in there.
final class PrivateBrowser: UIViewController {
    private let web: WKWebView
    private let url: URL

    static func screen(_ url: URL) -> UIViewController {
        let screen = UINavigationController(rootViewController: PrivateBrowser(url))
        screen.modalPresentationStyle = .fullScreen
        return screen
    }

    private init(_ url: URL) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        (self.url, web) = (url, WKWebView(frame: .zero, configuration: configuration))
        super.init(nibName: nil, bundle: nil)
        title = url.host()
        navigationItem.leftBarButtonItem = UIBarButtonItem(systemItem: .close, primaryAction: UIAction { [weak self] _ in self?.dismiss(animated: true) })
    }
    required init?(coder: NSCoder) { nil }

    override func loadView() { view = web }
    override func viewDidLoad() {
        super.viewDidLoad()
        web.allowsBackForwardNavigationGestures = true
        web.load(URLRequest(url: url))
    }
}
