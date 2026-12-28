#if canImport(JavaBridge)
import WebKit

extension SourceWebPage: WKHTTPCookieStoreObserver {
    /// Scripts set some long after the page has loaded, and sources wait for those.
    func cookiesDidChange(in cookieStore: WKHTTPCookieStore) {
        if isReadingCookies { return }
        isReadingCookies = true
        Task {
            await lastMessageTask?.value
            isReadingCookies = false
            sendEvent("cookies")
        }
    }

    /// What sources and their requests have for the address, before it loads. What they deleted comes as expired.
    func setCookies(_ sent: [[String: Any]], for view: WKWebView) async {
        let store = view.configuration.websiteDataStore.httpCookieStore
        let old = await store.allCookies()
        var changed: Set<String> = []
        for cookie in sent {
            let key = Self.key(cookie["name"] as? String ?? "", cookie["domain"] as? String ?? "", cookie["path"] as? String ?? "/")
            changed.insert(key)
            if let date = cookie["expires"] as? Double, date <= Date.now.timeIntervalSince1970 * 1000 {
                for cookie in old where Self.key(cookie) == key { await store.deleteCookie(cookie) }
            } else if let cookie = Self.cookie(cookie) {
                await store.setCookie(cookie)
            }
        }
        // Java has these already, and may have newer ones by the time that the page says something.
        let all = await store.allCookies()
        for key in changed { cookies[key] = all.first { Self.key($0) == key } }
    }

    private static func key(_ name: String, _ domain: String, _ path: String) -> String { [name, domain.lowercased(), path].joined(separator: "\n") }
    private static func key(_ cookie: HTTPCookie) -> String { key(cookie.name, cookie.domain, cookie.path) }

    /// The site's cookies that changed since last time, for the source's own requests.
    func changedCookies() async -> [[String: Any]]? {
        guard let view, let host = view.url?.host()?.lowercased() else { return nil }
        let all = await view.configuration.websiteDataStore.httpCookieStore.allCookies()
        // A clearance only works with its user agent. `Clearance` handles those cookies.
        let found = all.filter {
            Clearance.domain(Clearance.cookieDomain($0), covers: host) && !Clearance.cookieNames.contains($0.name)
        }
        let fresh = found.filter {
            let known = cookies[Self.key($0)]
            return known?.value != $0.value || known?.expiresDate != $0.expiresDate
        }
        let left = Set(all.map(Self.key))
        let deleted = cookies.filter { !left.contains($0.key) }
        for cookie in fresh { cookies[Self.key(cookie)] = cookie }
        for key in deleted.keys { cookies[key] = nil }
        if fresh.isEmpty, deleted.isEmpty { return nil }
        return deleted.values.map { $0.plain(until: .init(timeIntervalSince1970: 0)) } + fresh.map { $0.plain(until: $0.expiresDate) }
    }

    static func cookie(_ from: [String: Any]) -> HTTPCookie? {
        var parts: [HTTPCookiePropertyKey: Any] = [.name: from["name"] ?? "", .value: from["value"] ?? "", .domain: from["domain"] ?? "", .path: from["path"] ?? "/"]
        if from["secure"] as? Bool == true { parts[.secure] = "TRUE" }
        if let date = from["expires"] as? Double { parts[.expires] = Date(timeIntervalSince1970: date / 1000) }
        return HTTPCookie(properties: parts)
    }
}
#endif
