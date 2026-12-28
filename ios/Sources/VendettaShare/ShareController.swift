import UIKit
import UniformTypeIdentifiers

/// Passes a shared link or text on to the app, as `vendetta://open?text=…`. The core decides what it means, see deep_links.rs.
/// Shows nothing unless the app can't be opened.
/// Public, because Apple's linker makes other symbols local to the module, and `-u` in Package.swift wouldn't find the class.
// parity: app.from-outside
@objc(ShareController)
public final class ShareController: UIViewController {
    private var hasStarted = false
    private var hasFinished = false

    override public func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        // The app is in front now, or the user has left. This also covers an iOS version that opens the app without calling back.
        NotificationCenter.default.addObserver(self, selector: #selector(finish), name: .NSExtensionHostDidEnterBackground, object: nil)
    }

    /// Before this, the view has no window and the responder chain doesn't reach the scene.
    override public func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !hasStarted else { return }
        hasStarted = true
        Task {
            let text = await sharedText()
            let timeout = Task {
                try await Task.sleep(for: .seconds(3))
                showInstructions(text: text)
            }
            // Finishing before iOS has answered would cancel the opening.
            let isOpen = await openApp(text: text)
            timeout.cancel()
            if isOpen { finish() } else { showInstructions(text: text) }
        }
    }

    /// The web address if there is one, because the text next to it is mostly just the title of the page.
    private func sharedText() async -> String {
        let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
        let attachments = items.flatMap { $0.attachments ?? [] }
        for attachment in attachments where attachment.hasItemConformingToTypeIdentifier(UTType.url.identifier) {
            if let url = await load(URL.self, from: attachment), ["http", "https"].contains(url.scheme?.lowercased()) { return url.absoluteString }
        }
        for attachment in attachments where attachment.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) {
            if let text = await load(String.self, from: attachment) { return text }
        }
        return items.compactMap(\.attributedContentText?.string).first ?? ""
    }
    private func load<Value: _ObjectiveCBridgeable & Sendable>(_ type: Value.Type, from attachment: NSItemProvider) async -> Value?
    where Value._ObjectiveCType: NSItemProviderReading {
        await withCheckedContinuation { continuation in
            _ = attachment.loadObject(ofClass: type) { value, _ in continuation.resume(returning: value) }
        }
    }

    /// iOS has no official way for a share extension to open its app: `NSExtensionContext.open` only works in other kinds of extensions,
    /// and `openURL:` does nothing since iOS 18. The scene and the application above this view still do it.
    private func openApp(text: String) async -> Bool {
        // Encodes everything else, because the core takes a text with a readable `://` in it as not encoded at all.
        let unreserved = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        guard let encoded = String(text.prefix(4000)).addingPercentEncoding(withAllowedCharacters: unreserved),
              let url = URL(string: "vendetta://open?text=\(encoded)") else { return false }
        var responder = next
        while let current = responder {
            if let scene = current as? UIWindowScene, await scene.open(url, options: nil) { return true }
            if let application = current as? UIApplication, await application.open(url, options: [:]) { return true }
            responder = current.next
        }
        return false
    }

    private func showInstructions(text: String) {
        guard !hasFinished else { return }
        var content = UIContentUnavailableConfiguration.empty()
        content.image = UIImage(systemName: "arrow.up.forward.app")
        content.secondaryText = String(localized: "open_yourself")
        content.button = .borderedProminent()
        content.button.title = String(localized: "copy")
        content.buttonProperties.primaryAction = UIAction { [weak self] _ in
            UIPasteboard.general.string = text
            self?.finish()
        }
        content.secondaryButton = .plain()
        content.secondaryButton.title = String(localized: "close")
        content.secondaryButtonProperties.primaryAction = UIAction { [weak self] _ in self?.finish() }
        view.backgroundColor = .systemBackground
        contentUnavailableConfiguration = content
    }

    @objc private func finish() {
        guard !hasFinished else { return }
        hasFinished = true
        extensionContext?.completeRequest(returningItems: nil)
    }
}
