#if canImport(JavaBridge)
import WebKit

extension SourceWebPage: WKNavigationDelegate, WKUIDelegate {
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url, Self.isWeb(url) else { return .cancel }
        guard action.targetFrame?.isMainFrame == true, url.scheme?.hasPrefix("http") == true else { return .allow }
        if loadsSuppliedText {
            loadsSuppliedText = false
            return .allow
        }
        let address = url.absoluteString
        if answeredUrls.remove(address) != nil { return .allow }
        var headers = action.request.allHTTPHeaderFields ?? [:]
        headers["User-Agent"] = webView.customUserAgent
        let request: [String: Any] = ["url": address, "method": action.request.httpMethod ?? "GET", "headers": headers]
        guard let answer = await requestDecision(request, isPage: true, isLink: requestedUrls.remove(address) == nil) else { return .allow }
        guard answer["status"] as? Int != 0, let body = Data(base64Encoded: answer["body"] as? String ?? "") else { return .cancel }
        answeredUrls.insert(address)
        webView.load(body, mimeType: answer["type"] as? String ?? "text/html", characterEncodingName: answer["encoding"] as? String ?? "utf-8", baseURL: url)
        return .cancel
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) { sendEvent("started", ["url": webView.url?.absoluteString ?? ""]) }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        sendEvent("title", ["title": webView.title ?? ""])
        sendEvent("finished", ["url": webView.url?.absoluteString ?? ""])
    }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { loadFailed(error) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { loadFailed(error) }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { sendEvent("gone") }

    private func loadFailed(_ error: Error) {
        // Stopped by the extension, or by another page taking over.
        if (error as? URLError)?.code == .cancelled || (error as NSError).domain == "WebKitErrorDomain" { return }
        failed(error.localizedDescription)
    }

    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping @MainActor (String?) -> Void) {
        guard prompt.hasPrefix("vendetta:"),
              let sent = try? JSONSerialization.jsonObject(with: Data(prompt.dropFirst("vendetta:".count).utf8)) as? [String: Any]
        else { return completionHandler(nil) }
        var call = Self.call(sent)
        call["event"] = "call"
        Task { [lastMessageTask, call] in
            await lastMessageTask?.value
            completionHandler(Self.json(await send(call)))
        }
    }
}
#endif
