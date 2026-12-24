import Foundation
import Observation
import VendettaCore

/// How the reader looks and behaves. Asked for on every frame, so what the core says is remembered.
// parity: reader.series-settings
@Observable
final class ReaderSettings {
    static let shared = ReaderSettings()
    @ObservationIgnored private var known: [String: ReaderOptions] = [:]
    /// In case the core can't say it again.
    @ObservationIgnored private var last: ReaderOptions?
    private var changes = 0

    subscript(series: String) -> ReaderOptions {
        access(keyPath: \.changes)
        if let options = known[series] { return options }
        guard let options = AppSettings.shared.reader(series) ?? last else { preconditionFailure("The reader needs the core") }
        (known[series], last) = (options, options)
        return options
    }
    func setMode(_ mode: ReaderMode, for series: String) {
        AppSettings.shared.setReaderMode(mode, series)
        reload()
    }
    /// One of the core's changes that count for the reader.
    func change(_ work: (Vendetta) throws -> Void) {
        AppSettings.shared.change(work)
        reload()
    }
    func reload() {
        known = [:]
        changes += 1
    }
}

// parity: reader.modes
extension ReaderMode {
    var symbol: String {
        switch self {
        case .automatic: "wand.and.stars"
        case .rightToLeft: "arrow.left"
        case .leftToRight: "arrow.right"
        case .vertical: "arrow.down"
        case .strip: "scroll"
        case .stripWithGaps: "rectangle.split.1x2"
        }
    }
}
