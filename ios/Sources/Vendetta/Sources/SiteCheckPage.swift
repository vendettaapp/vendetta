import Foundation
import WebKit

/// Loads the refused url in a web view and waits until the site lets it through.
final class SiteCheckPage: NSObject, WKNavigationDelegate {
    let url: URL
    let webView: WKWebView
    /// Called when the site asks something, which can happen more than once.
    var onInteractionNeeded: (() -> Void)?
    private var wasSolved = false
    private var finishedDomain: String??
    private var resultContinuation: CheckedContinuation<String?, Never>?

    init(url: URL) {
        self.url = url
        webView = Self.makeWebView()
        super.init()
        webView.navigationDelegate = self
    }

    /// The user agent of the check's web view. A clearance only works together with it.
    static func userAgent() async -> String? {
        try? await makeWebView().evaluateJavaScript("navigator.userAgent") as? String
    }
    static func makeWebView() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.applicationNameForUserAgent = "Mobile/15E148 Vendetta/\(Device.version)"
        return WKWebView(frame: .zero, configuration: config)
    }

    func load() { webView.load(URLRequest(url: url)) }

    /// The domain that the clearance covers, or nothing when the page was closed.
    func result() async -> String? {
        if let finishedDomain { return finishedDomain }
        return await withCheckedContinuation { resultContinuation = $0 }
    }

    func finish(_ domain: String?) {
        guard finishedDomain == nil else { return }
        finishedDomain = .some(domain)
        webView.stopLoading()
        resultContinuation?.resume(returning: domain)
        resultContinuation = nil
    }

    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if response.isForMainFrame, let http = response.response as? HTTPURLResponse {
            wasSolved = !SiteCheck.isSiteCheck(http)
            if !wasSolved { onInteractionNeeded?() }
        }
        return .allow
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { waitForClearance() }
    // An image or a file can stop loading as a page after the site has let it through.
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { failed() }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { failed() }

    private func failed() {
        if wasSolved { waitForClearance() } else if webView.window == nil { finish(nil) }
    }

    private func waitForClearance() {
        guard wasSolved, let host = url.host()?.lowercased() else { return }
        Task {
            let agent = try? await webView.evaluateJavaScript("navigator.userAgent") as? String
            // The clearance can arrive a moment after the page. Some sites open up without giving one.
            for _ in 0..<5 {
                let cookies = await webView.configuration.websiteDataStore.httpCookieStore.allCookies()
                if let agent, let clearance = Clearance.save(cookies, host: host, userAgent: agent) { return finish(clearance.domain) }
                try? await Task.sleep(for: .milliseconds(200))
            }
            finish(host)
        }
    }
}
