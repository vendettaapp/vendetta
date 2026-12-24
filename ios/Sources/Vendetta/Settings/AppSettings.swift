import Foundation
import Observation
import VendettaCore

/// The core's settings, kept at hand for screens that read them while drawing.
@Observable @dynamicMemberLookup
final class AppSettings {
    static let shared = AppSettings()
    @ObservationIgnored private var core: Vendetta?
    private var stored = usualAppOptions()
    /// Goes up with every change, for what isn't in `options`.
    private(set) var changes = 0

    var options: AppOptions {
        get { stored }
        set {
            guard newValue != stored else { return }
            let old = stored
            stored = newValue
            // What wasn't kept doesn't count either.
            if let core, core.attempt({ try $0.setAppOptions(options: newValue) }) == nil { stored = old }
            changes += 1
        }
    }

    func attach(_ core: Vendetta) {
        self.core = core
        reload()
    }
    /// After the core changed them itself.
    func reload() {
        if let core, let now = try? core.appOptions() { stored = now }
        ReaderSettings.shared.reload()
        Texts.reload()
        changes += 1
    }

    subscript<T>(dynamicMember path: WritableKeyPath<AppOptions, T>) -> T {
        get { options[keyPath: path] }
        set { options[keyPath: path] = newValue }
    }

    /// What counts while a series is read.
    func reader(_ series: String) -> ReaderOptions? { try? core?.readerOptions(series: series) }
    func change(_ work: (Vendetta) throws -> Void) { core?.attempt(work) }
    func setReaderMode(_ mode: ReaderMode, _ series: String) { core?.attempt { try $0.setReaderMode(series: series, mode: mode) } }
}

extension AppSettings {
    func pinnedFirst(_ sources: [ReadingSource]) -> [ReadingSource] {
        sources.filter { options.pinnedSources.contains($0.id) } + sources.filter { !options.pinnedSources.contains($0.id) }
    }
}

extension [String] {
    mutating func toggle(_ value: String) {
        if let index = firstIndex(of: value) { remove(at: index) } else { append(value) }
    }
}
