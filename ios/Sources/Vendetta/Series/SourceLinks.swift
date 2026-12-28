import Observation
import VendettaCore

/// What a series is read with, the preferred one first.
@Observable
final class SourceLinks {
    private let tracker: String
    @ObservationIgnored private var series: String
    @ObservationIgnored private let app: AppModel
    private(set) var all: [SourceLink] = []
    /// The page to pick one is open.
    var isLinking = false

    init(tracker: String, series: String, app: AppModel) {
        (self.tracker, self.series, self.app) = (tracker, series, app)
    }

    /// `series` once its page says what everything else on this device calls it.
    func reload(_ series: String? = nil) {
        if let series { self.series = series }
        all = app.core.logErrors { try $0.sourceLinks(tracker: tracker, series: self.series) } ?? []
    }
    /// One that is linked already becomes the preferred one.
    func link(_ link: SourceLink) {
        app.core.showErrors { try $0.linkSource(tracker: tracker, series: series, link: link) }
        sourceFound()
    }
    /// One was linked by itself.
    func sourceFound() {
        app.linksChanged()
        reload()
    }
    func unlink(_ link: SourceLink) {
        app.core.showErrors { try $0.unlinkSource(tracker: tracker, series: series, link: link) }
        sourceFound()
    }
}
