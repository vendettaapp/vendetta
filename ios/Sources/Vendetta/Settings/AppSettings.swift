import Foundation
import Observation
import VendettaCore

/// The core's settings, kept at hand for screens that read them while drawing.
@Observable @dynamicMemberLookup
final class AppSettings {
    static let shared = AppSettings()
    @ObservationIgnored private(set) var core: Vendetta?
    private var storedOptions = defaultAppOptions() {
        didSet { if storedOptions.dnsProvider != oldValue.dnsProvider { DnsResolver.setProvider(storedOptions.dnsProvider) } }
    }
    /// Goes up with every change, for what isn't in `options`.
    private(set) var revision = 0

    var options: AppOptions {
        get { storedOptions }
        set {
            guard newValue != storedOptions else { return }
            let old = storedOptions
            storedOptions = newValue
            // What wasn't kept doesn't count either.
            if let core, core.showErrors({ try $0.setAppOptions(options: newValue) }) == nil { storedOptions = old }
            revision += 1
        }
    }

    func setCore(_ core: Vendetta) {
        self.core = core
        reload()
    }
    /// After the core changed them itself.
    func reload() {
        if let core, let now = core.logErrors({ try $0.appOptions() }) { storedOptions = now }
        ReaderSettings.shared.reload()
        Texts.reload()
        revision += 1
    }

    subscript<T>(dynamicMember path: WritableKeyPath<AppOptions, T>) -> T {
        get { options[keyPath: path] }
        set { options[keyPath: path] = newValue }
    }

    /// What counts while a series is read.
    func reader(_ scope: ReaderScope) -> ReaderOptions? { try? core?.readerOptions(scope: scope) }
    func update(_ work: (Vendetta) throws -> Void) { core?.showErrors(work) }
    func setReaderMode(_ mode: ReaderMode, _ scope: ReaderScope) { core?.showErrors { try $0.setReaderMode(scope: scope, mode: mode) } }
}

extension AppSettings {
    func pinnedFirst(_ sources: [ReadingSource]) -> [ReadingSource] {
        sources.filter { options.pinnedSources.contains($0.id) } + sources.filter { !options.pinnedSources.contains($0.id) }
    }
}

extension Array where Element: Equatable {
    mutating func toggle(_ value: Element) {
        if let index = firstIndex(of: value) { remove(at: index) } else { append(value) }
    }
}
