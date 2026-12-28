import SafariServices
import SwiftUI
import VendettaCore

/// Shows websites on top of the app, when the user likes it that way, and hands addresses to other apps.
// parity: app.links
enum Browser {
    static func open(_ url: URL) -> OpenURLAction.Result {
        if Demo.isOn, ["http", "https"].contains(url.scheme?.lowercased()), let top = UIApplication.shared.topScreen {
            top.present(PrivateBrowser.screen(url), animated: true)
            return .handled
        }
        guard AppSettings.shared.opensLinksInApp, ["http", "https"].contains(url.scheme?.lowercased()), let top = UIApplication.shared.topScreen else { return .systemAction }
        top.present(SFSafariViewController(url: url), animated: true)
        return .handled
    }

    /// To the browser itself, which can download, or to the app that an address belongs to.
    static func openExternally(for url: URL) {
        if Demo.isOn { _ = open(url) } else { UIApplication.shared.open(url) }
    }
    /// What iOS lets the app do.
    static func openSystemSettings() {
        if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
    }
    static func openReport(hasLog: Bool) {
        if let url = URL(string: issueUrl(hasLog: hasLog)) { openExternally(for: url) }
    }
    static func openDiscord() {
        if let url = URL(string: discordUrl()) { openExternally(for: url) }
    }

    static func share(_ url: URL) {
        guard let top = UIApplication.shared.topScreen, let view = top.view else { return }
        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        // An iPad wants to know where it comes from.
        sheet.popoverPresentationController?.sourceView = view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 0, height: 0)
        top.present(sheet, animated: true)
    }
}

extension UIApplication {
    /// What is in front of everything else, to put something on top of it.
    var topScreen: UIViewController? {
        let scenes = connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        var top = scene?.windows.first(where: \.isKeyWindow)?.rootViewController
        while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
        return top
    }
}
