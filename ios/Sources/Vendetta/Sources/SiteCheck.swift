import SwiftUI
import WebKit

/// When Cloudflare asks whether there is a person, this shows its page so that the user can answer.
/// The pass that Cloudflare then gives is used for later requests to the same site, until it runs out.
// parity: sources.check
final class SiteCheck {
    static let shared = SiteCheck()

    /// Sites whose page was closed, or whose pass didn't work. They only ask again after "Open Check".
    private var declined: Set<String> = []
    private var passed: [String: Date] = [:]
    private var running: [String: Task<Bool, Never>] = [:]
    private var last: Task<Bool, Never>?

    nonisolated static func isNeeded(_ response: HTTPURLResponse) -> Bool {
        [403, 503].contains(response.statusCode) && response.value(forHTTPHeaderField: "cf-mitigated") == "challenge"
    }

    /// Whether a request that was sent at `sent` and refused is worth sending again.
    func pass(_ url: URL, sent: Date) async -> Bool {
        guard let host = url.host()?.lowercased(), !declined.contains(host) else { return false }
        if let task = running[host] { return await task.value }
        // One page at a time. Sites share a pass between their subdomains, so the page before may have settled this one.
        let task = Task { [last] in
            _ = await last?.value
            if passed.contains(where: { $0.value > sent && Clearance.domain($0.key, covers: host) }) { return true }
            return await show(url, host: host)
        }
        running[host] = task
        last = task
        defer { running[host] = nil }
        return await task.value
    }

    func decline(_ url: URL?) {
        if let host = url?.host()?.lowercased() { declined.insert(host) }
    }
    func allow(_ url: URL?) {
        if let host = url?.host()?.lowercased() { declined.remove(host) }
    }

    private func show(_ url: URL, host: String) async -> Bool {
        let page = CheckPage(url: url)
        var screen: UIViewController?
        // The web view may still have a pass from before, and then there is nothing to ask.
        page.onQuestion = {
            guard screen == nil else { return }
            guard let presenter = UIApplication.shared.topScreen else { return page.finish(nil) }
            let controller = UIHostingController(rootView: CheckScreen(page: page, host: host))
            screen = controller
            presenter.present(controller, animated: true)
            // UIKit silently refuses while another screen is on its way in or out. Nobody could answer or close it then.
            Task {
                try? await Task.sleep(for: .seconds(2))
                if controller.viewIfLoaded?.window == nil { page.finish(nil) }
            }
        }
        page.load()
        let domain = await page.result()
        page.onQuestion = nil
        screen?.dismiss(animated: true)
        guard let domain else {
            if screen != nil { declined.insert(host) }
            return false
        }
        passed[domain] = .now
        return true
    }
}

private struct CheckScreen: View {
    let page: CheckPage
    let host: String

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Text(T.siteCheck.explained(site: host))
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 24)
                    .padding(.bottom, 12)
                WebPage(view: page.webView).ignoresSafeArea(edges: .bottom)
            }
            .navigationTitle(T.siteCheck.siteCheck)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(T.common.cancel) { page.finish(nil) } }
                ToolbarItem(placement: .primaryAction) {
                    Button(T.siteCheck.reload, systemImage: "arrow.clockwise") { page.load() }
                }
            }
        }
        .onDisappear { page.finish(nil) }
    }
}

private struct WebPage: UIViewRepresentable {
    let view: WKWebView
    func makeUIView(context: Context) -> WKWebView { view }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
