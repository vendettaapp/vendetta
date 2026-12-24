import Foundation
import Network
import VendettaCore

/// Whether loading costs something.
final class Connection {
    static let shared = Connection()
    private nonisolated static let monitor = NWPathMonitor()
    nonisolated static var isOffline: Bool { monitor.currentPath.status == .unsatisfied }
    var isExpensive: Bool { Self.monitor.currentPath.isExpensive || Self.monitor.currentPath.isConstrained }
    /// Told when that may be different.
    var changed: () -> Void = {}
    static let isBack = Notification.Name("connection is back")
    private init() {
        Self.monitor.pathUpdateHandler = { path in
            guard path.status == .satisfied else { return }
            Task { @MainActor in
                Connection.shared.changed()
                NotificationCenter.default.post(name: Connection.isBack, object: nil)
            }
        }
        Self.monitor.start(queue: .global(qos: .utility))
    }
}

/// Keeps redirects inside a plugin's list of hosts, and a site's pass with that site.
nonisolated final class RedirectGuard: NSObject, URLSessionTaskDelegate {
    let hosts: [String]?
    private let progress: (@Sendable (Double) -> Void)?
    /// Set once, before the task starts.
    nonisolated(unsafe) private var watching: NSKeyValueObservation?
    init(hosts: [String]?, progress: (@Sendable (Double) -> Void)? = nil) { (self.hosts, self.progress) = (hosts, progress) }

    func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) {
        guard let progress else { return }
        watching = task.observe(\.countOfBytesReceived) { task, _ in
            let (now, all) = (task.countOfBytesReceived, task.countOfBytesExpectedToReceive)
            if all > 0 { progress(min(Double(now) / Double(all), 1)) }
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest) async -> URLRequest? {
        guard let url = request.url, url.scheme == "https", let host = url.host() else { return nil }
        if let hosts, !hosts.contains(where: { $0 == "*" || $0 == host || ($0.hasPrefix("*.") && host.hasSuffix($0.dropFirst())) }) { return nil }
        var request = request
        if url.origin != task.originalRequest?.url?.origin { request.setValue(nil, forHTTPHeaderField: "Authorization") }
        SourceAccess.unsign(&request)
        guard let pass = Clearance.covering(task.originalRequest?.url), request.value(forHTTPHeaderField: "User-Agent") == pass.userAgent, !Clearance.domain(pass.domain, covers: host.lowercased())
        else { return request }
        request.setValue(nil, forHTTPHeaderField: "Cookie")
        request.setValue(Device.userAgent, forHTTPHeaderField: "User-Agent")
        return request
    }
}
