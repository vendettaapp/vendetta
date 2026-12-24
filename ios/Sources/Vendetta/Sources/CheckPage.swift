import Foundation
import WebKit

/// Loads the refused address in a web view and waits until the site lets it through.
final class CheckPage: NSObject, WKNavigationDelegate {
    let url: URL
    let webView: WKWebView
    /// Called when the site asks something, which can happen more than once.
    var onQuestion: (() -> Void)?
    private var letThrough = false
    private var finished: String??
    private var waiting: CheckedContinuation<String?, Never>?

    init(url: URL) {
        self.url = url
        webView = Self.makeWebView()
        super.init()
        webView.navigationDelegate = self
    }

    /// The browser name that the check's web view has. Passes only work together with it.
    static func userAgent() async -> String? {
        try? await makeWebView().evaluateJavaScript("navigator.userAgent") as? String
    }
    private static func makeWebView() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.applicationNameForUserAgent = "Mobile/15E148 Vendetta/\(Device.version)"
        return WKWebView(frame: .zero, configuration: config)
    }

    func load() { webView.load(URLRequest(url: url)) }

    /// The domain the pass covers, or nothing when the page was closed.
    func result() async -> String? {
        if let finished { return finished }
        return await withCheckedContinuation { waiting = $0 }
    }

    func finish(_ domain: String?) {
        guard finished == nil else { return }
        finished = .some(domain)
        webView.stopLoading()
        waiting?.resume(returning: domain)
        waiting = nil
    }

    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if response.isForMainFrame, let http = response.response as? HTTPURLResponse {
            letThrough = !SiteCheck.isNeeded(http)
            if !letThrough { onQuestion?() }
        }
        return .allow
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { settle() }
    // An image or a file can stop loading as a page after the site has let it through.
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { failed() }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { failed() }

    private func failed() {
        if letThrough { settle() } else if webView.window == nil { finish(nil) }
    }

    private func settle() {
        guard letThrough, let host = url.host()?.lowercased() else { return }
        Task {
            let agent = try? await webView.evaluateJavaScript("navigator.userAgent") as? String
            // The pass can arrive a moment after the page. Some sites open up without giving one.
            for _ in 0..<5 {
                let cookies = await webView.configuration.websiteDataStore.httpCookieStore.allCookies()
                if let agent, let pass = Clearance.save(cookies, host: host, userAgent: agent) { return finish(pass.domain) }
                try? await Task.sleep(for: .milliseconds(200))
            }
            finish(host)
        }
    }
}
