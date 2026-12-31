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
        let pages = spreads(in: .zero).flatMap(\.pages).filter { $0.region != .whole }
        return Dictionary(pages.map { ($0.page, $0.region) }, uniquingKeysWith: { $1 })
    }
    private func metrics(_ chapter: ReaderChapter) -> [PageMetrics] {
        chapter.pages.map { PageMetrics(heightRatio: $0.heightRatio.map(Double.init), isUnpaired: unpairedPages.contains($0), isDoubleSpread: $0.isDoubleSpread == true, widePageChoice: $0.widePageChoice) }
    }
    /// The spreads for a window of this size.
    func spreads(in size: CGSize) -> [Spread] {
        parts.flatMap { part -> [Spread] in
            switch part {
            case .transition(let transition): return [.transition(transition)]
            case .pages(let index):
                let chapter = openChapters[Int(index)]
                return groupIntoSpreads(pages: metrics(chapter), options: options, mode: mode, frame: size.readerFrame).map { pages in
                    .pages(pages.map { .init(page: chapter.pages[Int($0.page)], region: $0.region) })
                }
            }
        }
    }

    // parity: reader.wide-page
    /// The other ways to show a wide page. Empty for all other pages, and in long strips.
    func otherOptions(for page: ReaderPage) -> [WidePageOption] {
        guard let chapter = chapter(page.chapter) else { return [] }
        return otherWidePageOptions(pages: metrics(chapter), page: UInt32(page.index), options: options, mode: mode, frame: (viewer?.size ?? .zero).readerFrame)
    }
    /// Shows a wide page in another way, at one of its halves if it is split.
    func show(_ page: ReaderPage, as option: WidePageOption) {
        page.widePageChoice = option.choice
        viewer?.reload()
        viewer?.go(to: page, offset: option.isSecondHalf ? 1 : 0)
        // Its layout may be another one, even if the whole page was visible before.
        viewer?.redraw(page)
    }
}

extension CGSize {
    /// iOS doesn't say where an iPhone folds, so the pages of a pair meet in the middle.
    var readerFrame: ReaderFrame { ReaderFrame(width: width, height: height, pointSize: 1, hinge: nil) }
}
