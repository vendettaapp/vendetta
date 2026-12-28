import Foundation
import Observation
import VendettaCore

/// A chapter in the reader, open or still loading.
@Observable
final class ReaderChapter: Identifiable {
    enum State {
        case loading
        case failed(CoreError)
        /// No source has a chapter that clearly matches, so the user picks one.
        case unmatched
        case ready
    }
    let chapter: Chapter
    var state = State.loading
    var pages: [ReaderPage] = []
    /// All pages from the source, with the hidden ones.
    @ObservationIgnored var allPages: [ReaderPage] = []
    /// All pages that aren't hidden, but at least one.
    var visiblePages: [ReaderPage] {
        let shown = allPages.filter(\.isVisible)
        return shown.isEmpty ? Array(allPages.prefix(1)) : shown
    }
    /// The number of pages from the source, with the hidden ones.
    var sourcePageCount = 0
    /// The chapters of the source that was asked last.
    var lookup: ChapterLookup?
    /// The source of the pages. It is tried first when the chapter loads again.
    var link: SourceLink?
    var sourceChapter: SourceChapter?
    /// All versions of the chapter on its source, if there are several.
    var releases: [SourceChapter] = []
    /// The website of the chapter. Set shortly after the chapter is open.
    var url: URL?
    /// The user picked the source's chapter, so a download may be another chapter.
    var isMatchedByUser = false
    /// The end was read, so the session needs no further reports.
    @ObservationIgnored var isFinished = false
    /// Whether its end was compared with other chapters.
    @ObservationIgnored var isEndCompared = false
    /// The pages are from the cache, and the source is asked again meanwhile.
    @ObservationIgnored var isCachedVersion = false
    /// Opened by going back to its last page. Its end is visible then, but wasn't read.
    var wasEnteredFromEnd = false
    var loadTask: Task<Void, Never>?

    init(_ chapter: Chapter) { self.chapter = chapter }
    var id: String { chapter.id }
    var isReady: Bool { if case .ready = state { true } else { false } }
    var isLoading: Bool { if case .loading = state { true } else { false } }
    /// The chapter as the core's session needs it.
    var sessionChapter: SessionChapter { SessionChapter(id: id, visiblePages: pages.map { UInt32($0.sourceIndex) }, pageCount: UInt32(sourcePageCount), wasEnteredFromEnd: wasEnteredFromEnd) }
}

/// The transition between two chapters. A side is nil if no chapter is open there.
struct ReaderTransition: Hashable {
    let before: String?
    let after: String?
    var shows = ChapterTransition.card
    /// Whether `other` is the same transition after another chapter was opened.
    func isSameTransition(_ other: ReaderTransition) -> Bool { before != nil && before == other.before || after != nil && after == other.after }
}

/// The view that shows the pages. The model moves it, and it reports its position to the model.
protocol ReaderViewer: AnyObject {
    /// Has to be called when chapters or settings change.
    func reload()
    /// `offset` is the point of the page to show in the middle of the screen. 0 shows the top of the page.
    func go(to page: ReaderPage, offset: Double)
    func turn(_ step: Int)
    /// The pages that can be cropped together with `page`, including itself, from top to bottom or left to right.
    func adjacentPages(_ page: ReaderPage) -> (pages: [ReaderPage], isStacked: Bool)
    var isZoomed: Bool { get }
    func setAutomatic(_ isOn: Bool)
    /// Has to be called when the size of a page changes.
    func pageSizeChanged(_ page: ReaderPage)
    /// Has to be called when a page is loaded again.
    func redraw(_ page: ReaderPage)
}
