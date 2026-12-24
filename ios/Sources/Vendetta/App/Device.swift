import AuthenticationServices
import Foundation
import OSLog
import UIKit
import VendettaCore

/// What the Rust core needs from iOS.
nonisolated final class Device: Platform {
    private let session: URLSession
    static let logger = Logger(subsystem: "party.cleo.vendetta", category: "core")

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
    /// Says plainly who is asking, so that sites can recognise the app.
    static let userAgent = "Vendetta/\(version) (iOS)"

    func http(request: HttpRequest) async throws -> HttpResponse {
        guard let url = URL(string: request.url) else {
            throw CoreError.Internal(reason: T.failures.badUrl(address: request.url))
        }
        var r = URLRequest(url: url)
        r.httpMethod = request.method
        r.httpBody = request.body
        r.httpShouldHandleCookies = request.cookies
        if request.timeoutSeconds > 0 { r.timeoutInterval = TimeInterval(request.timeoutSeconds) }
        for (name, value) in request.headers { r.setValue(value, forHTTPHeaderField: name) }
        // Being put to sleep between sending and hearing back would lose a renewed login for good.
        let awake = request.method == "GET" ? nil : await StayAwake()
        defer { if let awake { Task { await awake.end() } } }
        do {
            let (body, http) = try await session.checked(r, hosts: request.allowedHosts)
            var headers: [String: String] = [:]
            for (name, value) in http.allHeaderFields {
                if let name = name as? String, let value = value as? String { headers[name.lowercased()] = value }
            }
            return HttpResponse(status: UInt16(clamping: http.statusCode), headers: headers, body: body)
        } catch let error as URLError {
            if error.code == .appTransportSecurityRequiresSecureConnection {
                throw CoreError.Plugin(reason: T.device.withoutHttpsOnlyServersOn)
            }
            let offline = [.notConnectedToInternet, .dataNotAllowed, .internationalRoamingOff].contains(error.code)
            throw CoreError.Network(reason: error.localizedDescription, offline: offline)
        }
    }

    func authorize(url: String, callbackScheme: String) async throws -> String {
        guard let url = URL(string: url) else { throw CoreError.Internal(reason: T.device.badSignInAddress) }
        return try await SignIn.shared.run(url, scheme: callbackScheme).absoluteString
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

    func log(message: String) {
        Self.logger.notice("\(message, privacy: .public)")
    }
}

/// Asks iOS for a little time should the app leave the screen.
final class StayAwake {
    private var task = UIBackgroundTaskIdentifier.invalid

    init() {
        task = UIApplication.shared.beginBackgroundTask { [weak self] in self?.end() }
    }
    func end() {
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
    }
}

/// Signs in with the system browser, which shares its cookies, so whoever is signed in there only has to agree.
private final class SignIn: NSObject, ASWebAuthenticationPresentationContextProviding {
    static let shared = SignIn()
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
