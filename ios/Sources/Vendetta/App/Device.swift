import AuthenticationServices
import Foundation
import UIKit
import VendettaCore

/// What the Rust core needs from iOS.
nonisolated final class Device: Platform {
    private let session: URLSession

    init() {
        let config = URLSessionConfiguration.default
        // The core decides what to keep.
        config.urlCache = nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest = 20
        config.httpAdditionalHeaders = ["User-Agent": Self.userAgent]
        session = URLSession(configuration: config)
    }

    static let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"
    /// Names the app, so that sites can recognize it.
    static let userAgent = "Vendetta/\(version) (iOS)"

    /// In bytes, with what iOS would clear for something the user asks for.
    static var freeSpace: UInt64? {
        (try? URL.documentsDirectory.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]))?.volumeAvailableCapacityForImportantUsage.map(UInt64.init(clamping:))
    }

    func http(request: HttpRequest) async throws -> HttpResponse {
        guard let url = URL(string: request.url) else {
            // Without what comes after it, which can be a key.
            throw CoreError.Internal(reason: T.failures.badUrl(address: String(request.url.prefix { $0 != "?" })))
        }
        var r = URLRequest(url: url)
        r.httpMethod = request.method
        r.httpBody = request.body
        r.httpShouldHandleCookies = request.usesCookies
        if request.timeoutSeconds > 0 { r.timeoutInterval = TimeInterval(request.timeoutSeconds) }
        for (name, value) in request.headers { r.setValue(value, forHTTPHeaderField: name) }
        // Being put to sleep between sending and hearing back would lose a renewed login for good.
        let awake = request.method == "GET" ? nil : await BackgroundTime()
        defer { if let awake { Task { await awake.end() } } }
        do {
            let (body, http) = try await session.checked(r, isLogged: false, isAwaited: request.isAwaited, hosts: request.allowedHosts, maxBytes: Int64(clamping: request.maxBytes))
            var headers: [String: String] = [:]
            for (name, value) in http.allHeaderFields {
                if let name = name as? String, let value = value as? String { headers[name.lowercased()] = value }
            }
            return HttpResponse(status: UInt16(clamping: http.statusCode), headers: headers, body: body)
        } catch let error as URLError {
            if error.code == .appTransportSecurityRequiresSecureConnection {
                throw CoreError.Plugin(reason: T.device.withoutHttpsOnlyServersOn)
            }
            let untrusted: [URLError.Code] = [.serverCertificateUntrusted, .serverCertificateHasUnknownRoot, .serverCertificateHasBadDate, .serverCertificateNotYetValid]
            if untrusted.contains(error.code) { throw untrustedCertificateError() }
            let offline = [.notConnectedToInternet, .dataNotAllowed, .internationalRoamingOff].contains(error.code)
            throw CoreError.Network(reason: error.localizedDescription, isOffline: offline)
        }
    }

    func authorize(url: String, callbackScheme: String) async throws -> String {
        guard let url = URL(string: url) else { throw CoreError.Internal(reason: T.device.badSignInAddress) }
        return try await WebSignIn.shared.run(url, scheme: callbackScheme).absoluteString
    }

    func secret(key: String) -> String? {
        var query = Self.keychain(key)
        query[kSecReturnData] = true
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return String(decoding: data, as: UTF8.self)
    }

    func setSecret(key: String, value: String?) throws {
        let query = Self.keychain(key)
        guard let value else {
            let status = SecItemDelete(query as CFDictionary)
            guard status == errSecSuccess || status == errSecItemNotFound else { throw Self.keychainError(status) }
            return
        }
        // Updating in place never leaves a moment without a value.
        let new = [kSecValueData: Data(value.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly] as [CFString: Any]
        var status = SecItemUpdate(query as CFDictionary, new as CFDictionary)
        if status == errSecItemNotFound {
            status = SecItemAdd(query.merging(new) { $1 } as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw Self.keychainError(status) }
    }

    private static func keychain(_ key: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: "party.cleo.vendetta", kSecAttrAccount: key]
    }
    private static func keychainError(_ status: OSStatus) -> CoreError {
        .Internal(reason: T.failures.keychain(status: status))
    }

    func log(level: LogLevel, area: LogArea, message: String) { Logbook.add(level, area, message) }
}

/// Asks iOS for a little time should the app leave the screen.
final class BackgroundTime {
    private var task = UIBackgroundTaskIdentifier.invalid

    init() {
        task = UIApplication.shared.beginBackgroundTask { [weak self] in
            Logbook.add(.normal, .app, "The extra time in the background is over. Only downloads with an activity go on")
            self?.end()
        }
    }
    func end() {
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
    }
}

/// Signs in with the system browser, which shares its cookies, so a user the account that is signed in there only has to agree.
private final class WebSignIn: NSObject, ASWebAuthenticationPresentationContextProviding {
    static let shared = WebSignIn()
    private var session: ASWebAuthenticationSession?

    func run(_ url: URL, scheme: String) async throws -> URL {
        session?.cancel()
        defer { session = nil }
        return try await withCheckedThrowingContinuation { continuation in
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: scheme) { callback, error in
                if let callback {
                    continuation.resume(returning: callback)
                } else if (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin {
                    continuation.resume(throwing: CoreError.Cancelled)
                } else {
                    continuation.resume(throwing: CoreError.Internal(reason: error?.localizedDescription ?? T.device.signingInFailed))
                }
            }
            session.presentationContextProvider = self
            self.session = session
            // When this returns false, the handler above has been or will be called with the reason.
            session.start()
        }
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }
}
