import Foundation
import Observation
import VendettaCore

/// A chapter that was opened, or is about to be.
@Observable
final class ReaderChapter: Identifiable {
    enum State {
        case loading
        case failed(CoreError)
        /// No source has an obvious counterpart, so the reader picks one.
        case unsure
        case ready
    }
    let chapter: Chapter
    var state = State.loading
    var pages: [ReaderPage] = []
    /// How many the source sent, with the hidden ones.
    var total = 0
    /// What the last source that was asked has.
    var lookup: ChapterLookup?
    /// Where it comes from. Tried first when it loads again.
    var link: SourceLink?
    var found: SourceChapter?
    /// Its website. Known a moment after it opened.
    var address: URL?
    /// The reader said which one it is there, even if it was downloaded from elsewhere.
    var isPicked = false
    var isFinished = false
    /// It is being read, and wasn't only opened. Until then nothing about it is remembered.
    var counts = false
    /// Came into view from its last page, by going back. Seeing its end then doesn't mean it was read.
    var isFromEnd = false
    var work: Task<Void, Never>?

    init(_ chapter: Chapter) { self.chapter = chapter }
    var id: String { chapter.id }
    var isReady: Bool { if case .ready = state { true } else { false } }
}

/// The place between two chapters. One side is nil where nothing has been opened yet.
struct ReaderTurn: Hashable {
    let before: String?
    let after: String?
    /// Whether this is the same place, now that more chapters are open.
    func became(_ other: ReaderTurn) -> Bool { before != nil && before == other.before || after != nil && after == other.after }
}

/// What shows the pages. The model tells it where to go, and it tells the model where it is.
protocol ReaderPager: AnyObject {
    /// Chapters or settings changed.
    func reload()
    /// `offset` is how far down the page the middle of the screen should be; 0 shows its top.
    func go(to page: ReaderPage, offset: Double)
    func turn(_ step: Int)
    func automate(_ isOn: Bool)
    /// A page has another size than was thought.
    func measured(_ page: ReaderPage)
    /// The page was thrown away and has to come again.
    func redraw(_ page: ReaderPage)
}
