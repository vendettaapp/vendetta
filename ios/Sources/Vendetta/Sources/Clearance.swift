import Foundation

/// The passes themselves. Cloudflare ties each one to the browser name it was given to, so both are kept.
/// They are attached by hand: the web view's cookies don't carry over to the app's own cookie storage.
nonisolated struct Clearance: Codable {
    let domain: String
    let userAgent: String
    let cookies: [String: String]
    let expires: Date

    private static let key = "clearances"
    static let names = ["cf_clearance", "__cf_bm", "_cfuvid"]

    static func domain(_ domain: String, covers host: String) -> Bool {
        host == domain || host.hasSuffix("." + domain)
    }

    private static var all: [Clearance] {
        UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode([Clearance].self, from: $0) } ?? []
    }

    static func forgetAll() { UserDefaults.standard.removeObject(forKey: key) }

    /// Those that still work, for Java.
    static func passes() -> String {
        (try? JSONEncoder().encode(all.filter { $0.expires > .now })).map { String(decoding: $0, as: UTF8.self) } ?? "[]"
    }

    static func covering(_ url: URL?) -> Clearance? {
        guard let host = url?.host()?.lowercased() else { return nil }
        return all.first { domain($0.domain, covers: host) && $0.expires > .now }
    }

    /// Takes over Cloudflare's own cookies and nothing else.
    @MainActor
    static func save(_ found: [HTTPCookie], host: String, userAgent: String) -> Clearance? {
        func site(_ cookie: HTTPCookie) -> String {
            cookie.domain.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "."))
        }
        let relevant = found.filter { names.contains($0.name) && domain(site($0), covers: host) }
        guard let pass = relevant.first(where: { $0.name == "cf_clearance" }) else { return nil }
        let clearance = Clearance(
            domain: site(pass), userAgent: userAgent,
            cookies: Dictionary(relevant.map { ($0.name, $0.value) }) { first, _ in first },
            expires: pass.expiresDate ?? .now.addingTimeInterval(1800)
        )
        let kept = all.filter { $0.domain != clearance.domain && $0.expires > .now }
        UserDefaults.standard.set(try? JSONEncoder().encode(kept + [clearance]), forKey: key)
        return clearance
    }

    func sign(_ request: inout URLRequest) {
        request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        let stored = request.url.flatMap(HTTPCookieStorage.shared.cookies) ?? []
        let others = stored.filter { cookies[$0.name] == nil }
        let pairs = others.map { "\($0.name)=\($0.value)" } + cookies.map { "\($0)=\($1)" }
        request.setValue(pairs.joined(separator: "; "), forHTTPHeaderField: "Cookie")
        request.httpShouldHandleCookies = false
    }
}

nonisolated extension URLSession {
    /// Sends a request, letting the user answer a Cloudflare check on the way.
    /// Redirects stay inside `hosts`, when given. `progress` goes from 0 to 1, and stays away when the length isn't known.
    func checked(_ request: URLRequest, hosts: [String]? = nil, progress: (@Sendable (Double) -> Void)? = nil) async throws -> (Data, HTTPURLResponse) {
        // A pass is a cookie as well, so without any there is nothing that a check could change.
        let usesCookies = request.httpShouldHandleCookies
        func send() async throws -> (Data, HTTPURLResponse) {
            var request = request
            if usesCookies { Clearance.covering(request.url)?.sign(&request) }
            SourceAccess.sign(&request)
            let (data, response) = try await data(for: request, delegate: RedirectGuard(hosts: hosts, progress: progress))
            guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
            return (data, response)
        }
        let sent = Date.now
        let first = try await send()
        guard usesCookies, SiteCheck.isNeeded(first.1), let url = first.1.url ?? request.url,
              await SiteCheck.shared.pass(url, sent: sent) else { return first }
        let second = try await send()
        if SiteCheck.isNeeded(second.1) { await SiteCheck.shared.decline(url) }
        return second
    }
}
