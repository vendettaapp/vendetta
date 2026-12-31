import UIKit
import VendettaCore

extension CoreError {
    /// The page of a bot check, when one is in the way.
    var check: URL? {
        if case .Challenge(let url) = self { URL(string: url) } else { nil }
    }
    var title: String { describeError(error: self).title }
    var detail: String { describeError(error: self).text }
    /// Everything, for below a form.
    var sentences: String { describeError(error: self).sentences }
    /// For where there is room for a line.
    var short: String { describeError(error: self).summary }
}

extension CoreError {
    /// Writes down what an alert says, so that it can be found in the log.
    nonisolated func logAlert() {
        if case .Cancelled = self { return }
        Logbook.add(.problem, .app, "Shown to the user: \(describeError(error: self).title). Cause: \(logText)")
    }
    /// On top of whatever is open, where nothing else has a place for it.
    @MainActor func tell() {
        if case .Cancelled = self { return }
        logAlert()
        Task {
            // The menu or question that this came from has to be gone.
            try? await Task.sleep(for: .seconds(0.4))
            guard let top = UIApplication.shared.topScreen, !(top is UIAlertController) else { return }
            let said = describeError(error: self)
            let alert = UIAlertController(title: said.title, message: said.text.isEmpty ? nil : said.text, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: T.common.ok, style: .default))
            top.present(alert, animated: true)
        }
    }
}

nonisolated extension Error {
    /// Nothing to show when a screen was simply closed.
    var isCancellation: Bool {
        self is CancellationError || Task.isCancelled
    }
    var core: CoreError {
        if let error = self as? URLError {
            let isOffline = [.notConnectedToInternet, .dataNotAllowed, .internationalRoamingOff].contains(error.code)
            return .Network(reason: localizedDescription, isOffline: isOffline || Connection.isOffline)
        }
        if (self as? CocoaError)?.code == .fileWriteOutOfSpace { return .StorageFull }
        return self as? CoreError ?? .Internal(reason: localizedDescription)
    }
}
