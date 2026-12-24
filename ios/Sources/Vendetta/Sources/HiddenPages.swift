#if canImport(JavaBridge)
import SwiftUI
import WebKit

/// The web pages behind Android's WebView, which some extensions use to run a site's own scripts. Nobody sees them.
/// `vendetta.WebPages` in the extension host says what to do, and hears what happens.
// parity: sources.web-view
final class HiddenPages {
    static let shared = HiddenPages()
    private var pages: [Int: SourcePage] = [:]

    func hear(_ message: Data) {
        guard let message = try? JSONSerialization.jsonObject(with: message) as? [String: Any],
              let id = message["page"] as? Int, let action = message["do"] as? String else { return }
        if action == "close" { return pages.removeValue(forKey: id)?.close() ?? () }
        // Sources close every page they open, unless they break. Then the oldest goes.
        if pages[id] == nil, ["load", "run"].contains(action) {
            if pages.count >= 8, let oldest = pages.keys.min(), let page = pages.removeValue(forKey: oldest) {
                page.close()
                page.tell("closed")
            }
            pages[id] = SourcePage(id: id)
        }
        pages[id]?.hear(action, message)
    }
}

final class SourcePage: NSObject {
    private let id: Int
    var view: WKWebView?
    /// Messages from here go one after the other, as they happened.
    var last: Task<Void, Never>?
    private var loading: Task<Void, Never>?
    private var running: Task<Void, Never>?
    /// What Java knows of the site's cookies, by name and place.
    var cookies: [String: HTTPCookie] = [:]
    var isLookingAtCookies = false
    /// Addresses that the source opened itself, and those it has already been asked about.
    var opened: Set<String> = []
    var answered: Set<String> = []
    var ownText = false
    private var isClosed = false

    init(id: Int) { self.id = id }

    func hear(_ action: String, _ message: [String: Any]) {
        switch action {
        case "load":
            loading?.cancel()
            loading = Task { await load(message) }
        case "run": run(message["script"] as? String ?? "", call: message["call"] as? Int ?? 0)
        case "reload": view?.reload()
        case "back": view?.goBack()
        case "stop": view?.stopLoading()
        default: break
        }
    }

    func close() {
        isClosed = true
        loading?.cancel()
        view?.stopLoading()
        view?.configuration.userContentController.removeAllScriptMessageHandlers()
        view?.configuration.websiteDataStore.httpCookieStore.remove(self)
        view?.removeFromSuperview()
        view = nil
    }

    // MARK: Loading

    private func load(_ message: [String: Any]) async {
        guard let url = URL(string: message["url"] as? String ?? "") else { return failed(T.failures.theAddressIsntValid) }
        let view = view ?? makeView()
        self.view = view
        view.customUserAgent = message["agent"] as? String
        let content = view.configuration.userContentController
        content.removeAllUserScripts()
        content.removeAllContentRuleLists()
        content.addUserScript(WKUserScript(source: Self.objects(message["objects"] as? [String: [String: Bool]] ?? [:]), injectionTime: .atDocumentStart, forMainFrameOnly: false))
        content.addUserScript(WKUserScript(source: Self.requests, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        if message["images"] as? Bool == false, let rules = await Self.rules() { content.add(rules) }
        view.configuration.defaultWebpagePreferences.allowsContentJavaScript = message["scripts"] as? Bool ?? true
        await take(message["cookies"] as? [[String: Any]] ?? [], for: view)
        guard !Task.isCancelled, self.view === view else { return }

        if let text = message["text"] as? String {
            ownText = true
            view.load(Data(text.utf8), mimeType: message["type"] as? String ?? "text/html", characterEncodingName: "utf-8", baseURL: url)
            return
        }
        opened.insert(url.absoluteString)
        var request = URLRequest(url: url)
        for (name, value) in message["headers"] as? [String: String] ?? [:] { request.setValue(value, forHTTPHeaderField: name) }
        if let body = message["body"] as? String {
            request.httpMethod = "POST"
            request.httpBody = Data(base64Encoded: body)
            request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        }
        view.load(request)
    }

    private func makeView() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.suppressesIncrementalRendering = true
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.allowsInlineMediaPlayback = true
        config.websiteDataStore.httpCookieStore.add(self)
        config.userContentController.add(Ears(page: self), name: "vendetta")
        config.userContentController.addScriptMessageHandler(Ears(page: self), contentWorld: .page, name: "vendettaAsk")
        let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        let view = WKWebView(frame: window?.bounds ?? CGRect(x: 0, y: 0, width: 400, height: 800), configuration: config)
        view.navigationDelegate = self
        view.uiDelegate = self
        // Outside a window, WebKit slows a page's timers down until they hardly run. So it goes behind everything else.
        view.isUserInteractionEnabled = false
        view.accessibilityElementsHidden = true
        window?.insertSubview(view, at: 0)
        return view
    }

    private static var noImages: WKContentRuleList?
    private static func rules() async -> WKContentRuleList? {
        if let noImages { return noImages }
        let rules = #"[{"trigger":{"url-filter":".*","resource-type":["image"]},"action":{"type":"block"}}]"#
        noImages = try? await WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "no-images", encodedContentRuleList: rules)
        return noImages
    }

    // MARK: Scripts

    private func run(_ script: String, call: Int) {
        // Without a page there is an empty one, as on Android, which some sources use to calculate.
        running = Task { [running, loading] in
            await running?.value
            await loading?.value
            guard !isClosed else { return }
            let view = view ?? makeView()
            self.view = view
            view.evaluateJavaScript(script) { [weak self] result, _ in
                self?.tell("ran", ["call": call, "value": Self.json(result)])
            }
        }
    }

    static func json(_ value: Any?) -> String {
        guard let value, JSONSerialization.isValidJSONObject([value]),
              let data = try? JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed) else { return "null" }
        return String(decoding: data, as: UTF8.self)
    }

    func heard(_ message: WKScriptMessage) {
        guard let body = message.body as? [String: Any] else { return }
        if let requests = body["requests"] as? [[String: Any]] {
            // They have loaded already. This is only for sources that wait for a certain address to come by.
            Task { for request in requests { _ = await ask(request, isPage: false, isLink: false) } }
        } else {
            tell("call", Self.call(body))
        }
    }

    /// Any script of the site can send these, so nothing else of them counts.
    static func call(_ from: [String: Any]) -> [String: Any] { from.filter { ["object", "function", "values"].contains($0.key) } }

    func ask(_ request: [String: Any], isPage: Bool, isLink: Bool) async -> [String: Any]? {
        guard let url = request["url"] as? String else { return nil }
        var message: [String: Any] = ["event": "request", "url": url]
        message["method"] = request["method"] as? String ?? "GET"
        message["headers"] = request["headers"] as? [String: String] ?? [:]
        message["isPage"] = isPage
        message["isLink"] = isLink
        // Scripts expect that what they called before has arrived.
        await last?.value
        return await send(message) as? [String: Any]
    }

    // MARK: Telling Java

    func tell(_ event: String, _ more: [String: Any] = [:]) {
        var message = more
        message["event"] = event
        last = Task { [last, message] in
            await last?.value
            _ = await send(message)
        }
    }

    func send(_ message: [String: Any]) async -> Any? {
        var message = message
        message["page"] = id
        if let fresh = await freshCookies() { message["cookies"] = fresh }
        else if message["event"] as? String == "cookies" { return nil }
        guard JSONSerialization.isValidJSONObject(message), let data = try? JSONSerialization.data(withJSONObject: message) else { return nil }
        guard let answer = await ExtensionHost.tell(String(decoding: data, as: UTF8.self)) else { return nil }
        return try? JSONSerialization.jsonObject(with: answer, options: .fragmentsAllowed)
    }

    func failed(_ reason: String) { tell("failed", ["reason": reason, "url": view?.url?.absoluteString ?? ""]) }
}

/// WebKit holds on to whoever listens, so the page itself doesn't.
private final class Ears: NSObject, WKScriptMessageHandler, WKScriptMessageHandlerWithReply {
    weak var page: SourcePage?
    init(page: SourcePage) { self.page = page }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) { page?.heard(message) }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) async -> (Any?, String?) {
        guard let request = message.body as? [String: Any] else { return (nil, nil) }
        return (await page?.ask(request, isPage: false, isLink: false), nil)
    }
}
#endif
