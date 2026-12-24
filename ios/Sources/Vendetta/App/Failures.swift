import UIKit
import VendettaCore

extension CoreError {
    /// The page of a bot check, when one is in the way.
    var check: URL? {
        if case .Challenge(let url) = self { URL(string: url) } else { nil }
    }
    var title: String {
        switch self {
        case .Network(_, let offline): offline ? T.failures.youreOffline : T.failures.couldntConnect
        case .Http(let status) where status >= 500: T.failures.theSiteIsHavingTrouble
        case .Http(let status) where status == 404: T.failures.notFound
        case .Http, .Plugin, .Internal: T.failures.somethingWentWrong
        case .RateLimited: T.failures.tooManyRequests
        case .Challenge: T.failures.theSiteWantsToCheck
        case .LoginRequired: T.failures.signInAgain
        case .MissingPermission: T.failures.aPermissionIsOff
        case .Cancelled: T.failures.cancelled
        case .Incompatible: T.failures.vendettaNeedsAnUpdate
        }
    }
    var detail: String {
        switch self {
        case .Network(let reason, let offline): offline ? T.failures.checkYourConnectionAndTry : reason
        case .Http(let status): T.failures.serverStatus(status: status)
        case .RateLimited(let seconds): T.failures.tryAgainIn(seconds)
        case .Challenge: T.failures.openTheCheckAndAnswer
        case .LoginRequired: T.failures.theLoginHasEndedYour
        case .MissingPermission(let names):
            T.failures.permissions(names: Texts.list(names.map { T.common.quoted(name: $0) }))
        case .Cancelled: ""
        case .Plugin(let reason), .Internal(let reason): reason
        case .Incompatible(let required): T.failures.needsVersion(version: required)
        }
    }
}

extension CoreError {
    /// On top of whatever is open, where nothing else has a place for it.
    @MainActor func tell() {
        Device.logger.error("\(title, privacy: .public): \(detail, privacy: .public)")
        if case .Cancelled = self { return }
        Task {
            // The menu or question that this came from has to be gone.
            try? await Task.sleep(for: .seconds(0.4))
            guard let top = UIApplication.shared.topScreen, !(top is UIAlertController) else { return }
            let alert = UIAlertController(title: title, message: detail, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: T.common.ok, style: .default))
            top.present(alert, animated: true)
        }
    }
}

extension Error {
    /// Nothing to show when a screen was simply closed.
    var isCancellation: Bool {
        self is CancellationError || Task.isCancelled
    }
    var core: CoreError {
        self as? CoreError ?? .Internal(reason: localizedDescription)
    }
}
