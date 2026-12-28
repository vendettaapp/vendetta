import SwiftUI
import WebKit

/// Shows Cloudflare's check so that the user can answer it.
/// The clearance that Cloudflare then gives is used for later requests to the same site, until it runs out.
// parity: sources.check
final class SiteCheck {
    static let shared = SiteCheck()

    /// Sites whose page was closed, or whose clearance didn't work. They only ask again after "Open Check".
    private var declinedHosts: Set<String> = []
    /// Sites that the user waits for. For the others nothing opens by itself.
    private var foregroundHosts: Set<String> = []
    /// Sites whose check didn't pass without the user. Requests in the background don't load it again, as others wait behind it.
    private var interactiveHosts: Set<String> = []
    private var solvedAt: [String: Date] = [:]
    private var activeChecks: [String: Task<Bool, Never>] = [:]
    private var previousCheck: Task<Bool, Never>?

    nonisolated static func isSiteCheck(_ response: HTTPURLResponse) -> Bool {
        [403, 503].contains(response.statusCode) && response.value(forHTTPHeaderField: "cf-mitigated") == "challenge"
    }

    /// After a tap on "Open Check": shows the check of a page that a site refused. Without an address there is nothing to check.
    func open(_ url: URL?) async {
        guard let url, let host = url.host()?.lowercased() else { return }
        declinedHosts.remove(host)
        // One that runs in the background ends without showing anything.
        if let running = activeChecks[host] { _ = await running.value }
        _ = await solve(url, requestedAt: .now, canPrompt: true)
    }

    /// Whether a request that was sent at `requestedAt` and refused is worth sending again. The check only shows with `canPrompt`, for what
    /// the user waits for. Otherwise an error with a button takes the place of the result.
    func solve(_ url: URL, requestedAt: Date, canPrompt: Bool) async -> Bool {
        guard let host = url.host()?.lowercased(), !declinedHosts.contains(host), canPrompt || !interactiveHosts.contains(host) else { return false }
        if canPrompt { foregroundHosts.insert(host) }
        if let task = activeChecks[host] { return await task.value }
        // One page at a time. Sites share a clearance between their subdomains, so the page before may have settled this one.
        let task = Task { [previousCheck] in
            _ = await previousCheck?.value
            if solvedAt.contains(where: { $0.value > requestedAt && Clearance.domain($0.key, covers: host) }) { return true }
            return await show(url, host: host)
        }
        activeChecks[host] = task
        previousCheck = task
        defer {
            activeChecks[host] = nil
            foregroundHosts.remove(host)
        }
        return await task.value
    }

    func decline(_ url: URL?) {
        if let host = url?.host()?.lowercased() { declinedHosts.insert(host) }
    }

    private func show(_ url: URL, host: String) async -> Bool {
        let page = SiteCheckPage(url: url)
        var screen: UIViewController?
        // The web view may still have an earlier clearance, and then there is nothing to ask.
        page.onInteractionNeeded = {
            guard screen == nil else { return }
            guard self.foregroundHosts.contains(host), let presenter = UIApplication.shared.topScreen else {
                self.interactiveHosts.insert(host)
                return page.finish(nil)
            }
            let controller = UIHostingController(rootView: SiteCheckScreen(page: page, host: host))
            screen = controller
            presenter.present(controller, animated: true)
            // UIKit silently refuses while another screen is on its way in or out. It couldn't be answered or closed then.
            Task {
                try? await Task.sleep(for: .seconds(2))
                if controller.viewIfLoaded?.window == nil { page.finish(nil) }
            }
        }
        page.load()
        // Others wait behind this one, so a page that never says anything doesn't get forever.
        let limit = Task {
            try await Task.sleep(for: .seconds(30))
            if page.webView.window == nil { page.finish(nil) }
        }
        let domain = await page.result()
        limit.cancel()
        page.onInteractionNeeded = nil
        screen?.dismiss(animated: true)
        guard let domain else {
            if screen != nil { declinedHosts.insert(host) }
            return false
        }
        solvedAt[domain] = .now
        interactiveHosts.remove(host)
        return true
    }
}

private struct SiteCheckScreen: View {
    let page: SiteCheckPage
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

struct WebPage: UIViewRepresentable {
    let view: WKWebView
    func makeUIView(context: Context) -> WKWebView { view }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
