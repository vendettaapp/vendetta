import Foundation
import os
import VendettaCore

/// The logins of reading servers, added to requests for covers and pages that the app loads itself.
nonisolated enum SourceAccess {
    private static let stored = OSAllocatedUnfairLock<[ServerLogin]>(uncheckedState: [])

    static var logins: [ServerLogin] {
        get { stored.withLockUnchecked { $0 } }
        set { stored.withLockUnchecked { $0 = newValue } }
    }
    static func sign(_ request: inout URLRequest) {
        guard let login = logins.first(where: { covers(request.url, $0) }) else { return }
        request.setValue(login.authorization, forHTTPHeaderField: "Authorization")
    }
    /// After a redirect, which may lead away from the server.
    static func unsign(_ request: inout URLRequest) {
        let sent = request.value(forHTTPHeaderField: "Authorization")
        guard logins.contains(where: { $0.authorization == sent }), !logins.contains(where: { $0.authorization == sent && covers(request.url, $0) }) else { return }
        request.setValue(nil, forHTTPHeaderField: "Authorization")
    }

    /// Only the server itself and what is below its address: "http://home:4567" isn't "http://home:45678" or "http://home:4567@elsewhere".
    private static func covers(_ url: URL?, _ login: ServerLogin) -> Bool {
        guard let url, let server = URL(string: login.url), let origin = url.origin, origin == server.origin else { return false }
        let (path, base) = (url.path(percentEncoded: false), server.path(percentEncoded: false))
        return !path.split(separator: "/").contains("..") && (path + "/").hasPrefix(base.hasSuffix("/") ? base : base + "/")
    }
}

nonisolated extension URL {
    /// Scheme, host and port, which together say who gets a request.
    var origin: String? {
        guard let scheme = scheme?.lowercased(), let host = host()?.lowercased() else { return nil }
        return "\(scheme)://\(host):\(port ?? (scheme == "https" ? 443 : 80))"
    }
}
