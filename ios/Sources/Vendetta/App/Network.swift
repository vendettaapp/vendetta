import Foundation
import Network
import os
import VendettaCore

/// Whether there is a connection and whether it is metered.
final class Connection {
    static let shared = Connection()
    private nonisolated static let monitor = NWPathMonitor()
    nonisolated static var isOffline: Bool { monitor.currentPath.status == .unsatisfied }
    var isExpensive: Bool { Self.isMetered(Self.monitor.currentPath) }
    /// With a weaker Wi-Fi signal, iOS keeps mobile data ready beside it and calls both together expensive, often only for seconds.
    /// That is still Wi-Fi. A hotspot is Wi-Fi alone.
    nonisolated private static func isMetered(_ path: NWPath) -> Bool {
        path.isConstrained || path.isExpensive && !(path.usesInterfaceType(.wifi) && path.usesInterfaceType(.cellular))
    }
    /// Called when there is a connection again, or a different one.
    var onChange: () -> Void = {}
    /// Called on another thread and before `onChange`, because the next request may already use another network.
    nonisolated static let onInterfaceChange = OSAllocatedUnfairLock<@Sendable () -> Void>(initialState: {})
    static let reconnected = Notification.Name("connection is back")
    private struct Path: Equatable {
        let interface: String?
        let gateways: [NWEndpoint]
        let isMetered: Bool
    }
    private init() {
        let known = OSAllocatedUnfairLock<Path?>(initialState: nil)
        Self.monitor.pathUpdateHandler = { path in
            let new = path.status == .satisfied ? Path(interface: path.availableInterfaces.first?.name, gateways: path.gateways, isMetered: Self.isMetered(path)) : nil
            // Also comes every few seconds when only the signal changes.
            guard known.withLock({ old in defer { old = new }; return old != new }), new != nil else { return }
            Self.onInterfaceChange.withLock { $0 }()
            Task { @MainActor in
                Connection.shared.onChange()
                NotificationCenter.default.post(name: Connection.reconnected, object: nil)
            }
        }
        Self.monitor.start(queue: .global(qos: .utility))
    }
}

/// Whether the device is hot or saves power. Then less is loaded ahead of time.
// parity: app.strain
nonisolated enum DeviceLoad {
    static var isHigh: Bool { isHot || ProcessInfo.processInfo.isLowPowerModeEnabled }
    static var isHot: Bool { [.serious, .critical].contains(ProcessInfo.processInfo.thermalState) }
}

/// Sets the DNS server that looks up the hosts of all requests, also for those of extensions, but not for web views.
// parity: sources.names
enum DnsResolver {
    static func setProvider(_ lookup: DnsProvider) {
        let context = NWParameters.PrivacyContext.default
        guard let resolver = dnsServer(lookup: lookup), let url = URL(string: resolver.url) else {
            context.requireEncryptedNameResolution(false, fallbackResolver: nil)
            return context.flushCache()
        }
        context.requireEncryptedNameResolution(true, fallbackResolver: .https(url, serverAddresses: resolver.addresses.map { .hostPort(host: .init($0), port: 443) }))
        // Also what a network said before.
        context.flushCache()
    }
}

/// Keeps redirects inside a plugin's list of hosts, and a site's clearance with that site.
nonisolated final class RedirectGuard: NSObject, URLSessionTaskDelegate {
    let hosts: [String]?
    private let progress: (@Sendable (Double) -> Void)?
    /// Set once, before the task starts.
    nonisolated(unsafe) private var progressObservation: NSKeyValueObservation?
    init(hosts: [String]?, progress: (@Sendable (Double) -> Void)? = nil) { (self.hosts, self.progress) = (hosts, progress) }

    func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) {
        guard let progress else { return }
        progressObservation = task.observe(\.countOfBytesReceived) { task, _ in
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
        guard let clearance = Clearance.valid(task.originalRequest?.url), request.value(forHTTPHeaderField: "User-Agent") == clearance.userAgent, !Clearance.domain(clearance.domain, covers: host.lowercased())
        else { return request }
        request.setValue(nil, forHTTPHeaderField: "Cookie")
        request.setValue(Device.userAgent, forHTTPHeaderField: "User-Agent")
        return request
    }
}

nonisolated extension URL {
    /// Scheme, host and port, which together identify a server.
    var origin: String? {
        guard let scheme = scheme?.lowercased(), let host = host()?.lowercased() else { return nil }
        return "\(scheme)://\(host):\(port ?? (scheme == "https" ? 443 : 80))"
    }
}
