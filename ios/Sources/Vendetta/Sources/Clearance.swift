import Foundation
import os
import VendettaCore

/// The clearance that Cloudflare gives for an answered check. It only works with the user agent that it was given to, so both are saved.
/// Its cookies are attached by hand: the web view's cookies don't carry over to the app's own cookie storage.
nonisolated struct Clearance: Codable {
    let domain: String
    let userAgent: String
    let cookies: [String: String]
    let expires: Date

    private static let key = "clearances"
    static let cookieNames = ["cf_clearance", "__cf_bm", "_cfuvid"]

    static func domain(_ domain: String, covers host: String) -> Bool {
        host == domain || host.hasSuffix("." + domain)
    }

    /// Every request looks here.
    private static let stored = OSAllocatedUnfairLock(initialState:
        UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode([Clearance].self, from: $0) } ?? [])
    private static var all: [Clearance] { stored.withLock { $0 } }

    static func forgetAll() {
        stored.withLock { $0 = [] }
        UserDefaults.standard.removeObject(forKey: key)
    }

    /// Those that still work, for Java.
    static func encodedForExtensions() -> String {
        (try? JSONEncoder().encode(all.filter { $0.expires > .now })).map { String(decoding: $0, as: UTF8.self) } ?? "[]"
    }

    static func valid(_ url: URL?) -> Clearance? {
        guard let host = url?.host()?.lowercased() else { return nil }
        return all.first { domain($0.domain, covers: host) && $0.expires > .now }
    }

    static func cookieDomain(_ cookie: HTTPCookie) -> String { cookie.domain.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ".")) }

    /// Takes over Cloudflare's own cookies and nothing else.
    @MainActor
    static func save(_ found: [HTTPCookie], host: String, userAgent: String) -> Clearance? {
        let relevant = found.filter { cookieNames.contains($0.name) && domain(cookieDomain($0), covers: host) }
        guard let clearanceCookie = relevant.first(where: { $0.name == "cf_clearance" }) else { return nil }
        let clearance = Clearance(
            domain: cookieDomain(clearanceCookie), userAgent: userAgent,
            cookies: Dictionary(relevant.map { ($0.name, $0.value) }) { first, _ in first },
            expires: clearanceCookie.expiresDate ?? .now.addingTimeInterval(1800)
        )
        let kept = all.filter { $0.domain != clearance.domain && $0.expires > .now }
        stored.withLock { $0 = kept + [clearance] }
        UserDefaults.standard.set(try? JSONEncoder().encode(kept + [clearance]), forKey: key)
        return clearance
    }

    func addClearance(_ request: inout URLRequest) {
        request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        let stored = request.url.flatMap(HTTPCookieStorage.shared.cookies) ?? []
        let others = stored.filter { cookies[$0.name] == nil }
        let pairs = others.map { "\($0.name)=\($0.value)" } + cookies.map { "\($0)=\($1)" }
        request.setValue(pairs.joined(separator: "; "), forHTTPHeaderField: "Cookie")
        request.httpShouldHandleCookies = false
    }
}

nonisolated extension URLSession {
    /// Sends a request, letting the user answer a Cloudflare check on the way if they wait for it.
    /// Redirects stay inside `hosts`, when given. `progress` goes from 0 to 1, and stays away when the length isn't known.
    func checked(_ request: URLRequest, isLogged: Bool = true, isAwaited: Bool, hosts: [String]? = nil, maxBytes: Int64? = nil, progress: (@Sendable (Double) -> Void)? = nil) async throws -> (Data, HTTPURLResponse) {
        try await retryingAfterCheck(request, isLogged: isLogged, isAwaited: isAwaited) {
            let limits = RedirectGuard(hosts: hosts, progress: progress)
            return if let maxBytes { try await data(for: $0, delegate: limits, maxBytes: maxBytes) } else { try await data(for: $0, delegate: limits) }
        }
    }

    /// Stops once there is more than that, as a server could send without end. It counts unpacked, because little can unpack to a lot.
    @concurrent
    private func data(for request: URLRequest, delegate: RedirectGuard, maxBytes: Int64) async throws -> (Data, URLResponse) {
        let (body, response) = try await bytes(for: request, delegate: delegate)
        var (data, part) = (Data(), [UInt8]())
        part.reserveCapacity(1 << 16)
        for try await byte in body {
            part.append(byte)
            guard part.count == 1 << 16 else { continue }
            data.append(contentsOf: part)
            part.removeAll(keepingCapacity: true)
            if data.count > maxBytes { break }
        }
        data.append(contentsOf: part)
        guard data.count <= maxBytes else {
            body.task.cancel()
            throw CoreError.Plugin(reason: T.plugins.theFileIsTooLarge)
        }
        return (data, response)
    }

    /// For large files, which go straight to the disk as `place` and never into memory as a whole.
    func load(_ request: URLRequest, to place: URL, progress: (@Sendable (Double) -> Void)? = nil) async throws {
        let (file, response) = try await retryingAfterCheck(request, isLogged: true, isAwaited: false) { try await download(for: $0, delegate: RedirectGuard(hosts: nil, progress: progress)) }
        defer { try? FileManager.default.removeItem(at: file) }
        guard response.statusCode == 200 else { throw CoreError.Http(status: UInt16(clamping: response.statusCode)) }
        try FileManager.default.moveItem(at: file, to: place)
    }

    /// For the log, as the core only sees its own requests. `isLogged` is false for those.
    private static func log(_ request: URLRequest, _ startedAt: Date, _ response: HTTPURLResponse? = nil, _ body: Data? = nil, error: URLError? = nil) {
        // Most are fine, and there can be hundreds of pictures while scrolling.
        guard isRecording(option: .networkRequests) || isRecording(option: .networkContents) || response.map({ $0.statusCode >= 400 }) ?? true, let url = request.url else { return }
        let size = body.map { UInt64($0.count) }
        let hasContents = isRecording(option: .networkContents)
        logRequest(request: RequestRecord(
            method: request.httpMethod ?? "GET", url: url.absoluteString, milliseconds: UInt64(max(-startedAt.timeIntervalSinceNow, 0) * 1000),
            status: response.map { UInt16(clamping: $0.statusCode) }, error: error?.logText, byteCount: size, sentHeaders: hasContents ? request.allHTTPHeaderFields ?? [:] : [:],
            sentBody: hasContents ? request.httpBody : nil, headers: hasContents ? Dictionary(uniqueKeysWithValues: (response?.allHeaderFields ?? [:]).map { ("\($0)", "\($1)") }) : [:],
            body: hasContents ? body : nil))
    }

    private func retryingAfterCheck<Body>(_ request: URLRequest, isLogged: Bool, isAwaited: Bool, _ load: (URLRequest) async throws -> (Body, URLResponse)) async throws -> (Body, HTTPURLResponse) {
        // The clearance is a cookie as well, so without any there is nothing that a check could change.
        let usesCookies = request.httpShouldHandleCookies
        func send() async throws -> (Body, HTTPURLResponse) {
            var request = request
            if usesCookies { Clearance.valid(request.url)?.addClearance(&request) }
            let (body, response): (Body, URLResponse)
            let startedAt = Date.now
            do { (body, response) = try await load(request) } catch let error as URLError {
                if isLogged, error.code != .cancelled { Self.log(request, startedAt, error: error) }
                // Without its permission, iOS says that there is no network.
                // parity: sources.home-network
                guard error.code == .notConnectedToInternet, !Connection.isOffline, let host = request.url?.host(), isLocalNetworkHost(host: host) else { throw error }
                throw CoreError.Source(fault: .localNetworkDenied, failedSource: nil, reason: nil)
            }
            guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
            if isLogged { Self.log(request, startedAt, response, body as? Data) }
            return (body, response)
        }
        let sent = Date.now
        let first = try await send()
        guard usesCookies, SiteCheck.isSiteCheck(first.1), let url = first.1.url ?? request.url,
              await SiteCheck.shared.solve(url, requestedAt: sent, canPrompt: isAwaited) else { return first }
        let second = try await send()
        if SiteCheck.isSiteCheck(second.1) { await SiteCheck.shared.decline(url) }
        return second
    }
}
