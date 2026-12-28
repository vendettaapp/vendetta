import Foundation
import Observation
import UIKit
import VendettaCore

/// Caches the reader options, as they are read in every frame.
// parity: reader.series-settings
@Observable
final class ReaderSettings {
    static let shared = ReaderSettings()
    @ObservationIgnored private var cachedOptions: [ReaderScope: ReaderOptions] = [:]
    /// Used if the core can't load the options.
    @ObservationIgnored private var lastOptions: ReaderOptions?
    private var changes = 0

    subscript(scope: ReaderScope) -> ReaderOptions {
        access(keyPath: \.changes)
        if let options = cachedOptions[scope] { return options }
        guard let options = AppSettings.shared.reader(scope)?.effectiveAt(isDark: darkModeAndHour.isDark, hour: darkModeAndHour.hour) ?? lastOptions else { preconditionFailure("The reader needs the core") }
        (cachedOptions[scope], lastOptions) = (options, options)
        return options
    }
    /// Some options only apply at night or in dark mode.
    // parity: reader.at-night
    @ObservationIgnored private var darkModeAndHour = ReaderSettings.currentDarkModeAndHour
    private static var currentDarkModeAndHour: (isDark: Bool, hour: UInt32) {
        // The setting of the device, as the reader can have its own appearance.
        (UIScreen.main.traitCollection.userInterfaceStyle == .dark, UInt32(Calendar.current.component(.hour, from: .now)))
    }
    func updateTime() {
        let current = Self.currentDarkModeAndHour
        guard current != darkModeAndHour else { return }
        darkModeAndHour = current
        reload()
    }
    func setMode(_ mode: ReaderMode, for scope: ReaderScope) {
        AppSettings.shared.setReaderMode(mode, scope)
        reload()
    }
    /// Changes a setting and reloads the options.
    func change(_ update: (Vendetta) throws -> Void) {
        AppSettings.shared.update(update)
        reload()
    }
    func reload() {
        cachedOptions = [:]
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
        case .longStrip: "scroll"
        case .longStripWithGaps: "rectangle.split.1x2"
        }
    }
}
