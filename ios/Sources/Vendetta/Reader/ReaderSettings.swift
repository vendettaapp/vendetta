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
    /// Goes up with every change.
    private(set) var revision = 0

    subscript(scope: ReaderScope) -> ReaderOptions {
        access(keyPath: \.revision)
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
        revision += 1
    }

    /// The newest value of each setting that isn't saved yet.
    @ObservationIgnored private var unsaved: [String: @Sendable (Vendetta) throws -> Void] = [:]
    @ObservationIgnored private var isSaving = false
    /// For a slider, which has new values faster than they can be saved: this neither waits for the core nor saves the ones in between.
    func slide(_ id: String, to value: FormValue, for scope: ReaderScope, onError: @escaping (CoreError) -> Void) {
        guard let core = AppSettings.shared.core else { return }
        unsaved[id] = { try $0.changeReader(scope: scope, id: id, value: value) }
        guard !isSaving else { return }
        isSaving = true
        Task {
            while let (id, save) = unsaved.first {
                unsaved[id] = nil
                do { try await core.runInBackground(save) } catch { onError(error.core) }
                reload()
            }
            isSaving = false
        }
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
