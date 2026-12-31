import Foundation
import VendettaCore

/// A page of a chapter.
// parity: reader.crop, reader.picture
final class ReaderPage: Hashable, Identifiable {
    let chapter: String
    /// The index among the visible pages.
    var index: Int
    /// The index among all pages of the chapter. Saved positions and marks use it. It is final once the page is decided.
    var sourceIndex: Int
    /// The parts of images that the page is joined from. Empty for a page that is an image of its own.
    var pieces: [(image: ReaderPage, piece: PagePiece)] = []
    /// It isn't known yet whether the image is a page, so it isn't shown.
    var isUndecided = false
    /// The `eraserRevision` that this page was last checked with.
    var checkedRevision = 0
    /// The name of the copy without hidden parts. Nil if the page has none.
    var erasedCopyName: String?
    /// Nothing is left of the page after erasing, so it is left out.
    var isEmpty = false
    /// The user hid the page in this chapter.
    var isSkipped = false
    var isVisible: Bool { !isEmpty && !isSkipped }
    /// The hidden parts that were found on this page.
    var erasedHashes: [ImageHash] = []
    /// Hidden parts that are cut off at the edge of a neighboring page.
    var neighborPartialMatches: [PartialMatch] = []
    /// Nil for downloaded pages.
    var url: URL?
    /// The file name in the page cache, or the path of a downloaded page.
    let cacheName: String
    /// The app loads the image itself, without the source's code.
    let isDirect: Bool
    /// In pixels. Read from the file first, and exact once the page was decoded.
    var size: CGSize? { didSet { if size != oldValue { regionRatios = [:] } } }
    /// A cache, as long strips need the ratio of a region very often.
    private var regionRatios: [PageRegion: CGFloat] = [:]
    /// Whether one drawing spans both halves of a wide page. Nil if that wasn't checked.
    var isDoubleSpread: Bool?
    /// The empty rows between panels. Nil before the page was analyzed.
    var gaps: [PageGap]?
    /// In reading order. Empty if the page is read as a whole.
    var panels: [PagePanel] = []
    /// The share of the image that is downloaded.
    var progress = 0.0 { didSet { notifyViews() } }
    /// The error to show, once some retries have failed.
    var error: CoreError? {
        didSet {
            if error == nil { isMissing = false }
            notifyViews()
        }
    }
    /// Only this page can't be had, so reading goes on without it.
    var isMissing = false { didSet { if isMissing, !oldValue { for view in views.allObjects { view.onSettled?() } } } }
    /// What the page is waiting for, as long as it isn't visible.
    var stage = PageLoadStage.queued { didSet { if stage != oldValue { notifyViews() } } }
    /// How the user wants to see this wide page. Nil if it follows the setting for all of them.
    var widePageChoice: WidePageChoice?
    /// The views that show this page or a part of it.
    let views = NSHashTable<PageView>.weakObjects()
    func setMagnified(_ isMagnified: Bool) { for view in views.allObjects { view.isMagnified = isMagnified } }
    private func notifyViews() { for view in views.allObjects { view.refresh() } }
    /// The chapter was closed, so pending work for this page is pointless.
    var isDiscarded = false
    /// The decoded image was visible.
    var isLoaded = false
    /// Nothing more is expected of the page.
    var isSettled: Bool { isLoaded || isMissing }
    var heightRatio: CGFloat? { size.map { $0.height / max($0.width, 1) } }
    /// The height ratio of a region, or nil if the size of the page isn't known yet.
    func heightRatio(_ region: PageRegion) -> CGFloat? {
        if region == .whole { return heightRatio }
        if let cached = regionRatios[region] { return cached }
        guard let heightRatio else { return nil }
        let ratio = CGFloat(region.heightRatio(pageRatio: Double(heightRatio)))
        regionRatios[region] = ratio
        return ratio
    }
    static let defaultHeightRatio: CGFloat = VendettaCore.defaultHeightRatio()
    var location: PageLocation { PageLocation(chapter: chapter, page: UInt32(index)) }

    init(chapter: String, index: Int, cacheName: String) { (self.chapter, self.index, sourceIndex, self.cacheName, isDirect) = (chapter, index, index, cacheName, false) }
    init(chapter: String, index: Int, cacheName: String, pieces: [(image: ReaderPage, piece: PagePiece)]) {
        (self.chapter, self.index, sourceIndex, self.cacheName, isDirect, self.pieces) = (chapter, index, index, cacheName, false, pieces)
    }
    init(chapter: String, index: Int, _ page: PageImage) {
        (self.chapter, self.index, sourceIndex, url, cacheName, isDirect) = (chapter, index, index, URL(string: page.url), page.cacheName, page.isDirect)
    }
    /// The same page without the state of the reader.
    func copy() -> ReaderPage {
        guard let url else { return ReaderPage(chapter: chapter, index: sourceIndex, cacheName: cacheName, pieces: pieces.map { ($0.image.copy(), $0.piece) }) }
        return ReaderPage(chapter: chapter, index: sourceIndex, PageImage(url: url.absoluteString, cacheName: cacheName, isDirect: isDirect))
    }
    /// Whether the page comes from a source and not from a download.
    var isFromSource: Bool { url != nil || pieces.contains { $0.image.url != nil } }
    static func == (a: ReaderPage, b: ReaderPage) -> Bool { a === b }
    func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(self)) }
}
