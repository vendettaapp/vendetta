import Foundation
import VendettaCore

/// What is shown at once in the paged modes.
enum Spread: Hashable {
    struct Page: Hashable {
        let page: ReaderPage
        var region = PageRegion.whole
    }
    /// One page, half of one, or two next to each other in reading order.
    case pages([Page])
    case transition(ReaderTransition)

    var pages: [Page] { if case .pages(let pages) = self { pages } else { [] } }
}

extension ReaderModel {
    // parity: reader.wide-in-strips
    /// The regions of the wide pages in a long strip that are split or rotated.
    func regionsInLongStrip() -> [ReaderPage: PageRegion] {
        if options.longStripWidePages == .whole { return [:] }
        let pages = spreads(isLandscape: false).flatMap(\.pages).filter { $0.region != .whole }
        return Dictionary(pages.map { ($0.page, $0.region) }, uniquingKeysWith: { $1 })
    }
    func spreads(isLandscape: Bool) -> [Spread] {
        var spreads = leadingTransition.map { [Spread.transition($0)] } ?? []
        for chapter in openChapters where chapter.isReady {
            let metrics = chapter.pages.map { PageMetrics(heightRatio: $0.heightRatio.map(Double.init), isUnpaired: unpairedPages.contains($0), isDoubleSpread: $0.isDoubleSpread == true) }
            spreads += groupIntoSpreads(pages: metrics, options: options, mode: mode, isLandscape: isLandscape).map { pages in
                .pages(pages.map { .init(page: chapter.pages[Int($0.page)], region: $0.region) })
            }
            if let transition = transition(after: chapter) { spreads.append(.transition(transition)) }
        }
        return spreads
    }
}
