import Foundation
import VendettaCore

/// A page of a chapter.
// parity: reader.crop, reader.picture
final class ReaderPage: Hashable, Identifiable {
    let chapter: String
    /// The index among the visible pages.
    var index: Int
    /// The index among all pages from the source. Saved positions and marks use it.
    let sourceIndex: Int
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
    var error: CoreError? { didSet { notifyViews() } }
    /// The views that show this page or a part of it.
    let views = NSHashTable<PageView>.weakObjects()
    func setMagnified(_ isMagnified: Bool) { for view in views.allObjects { view.isMagnified = isMagnified } }
    private func notifyViews() { for view in views.allObjects { view.refresh() } }
    /// The chapter was closed, so pending work for this page is pointless.
    var isDiscarded = false
    /// The decoded image was visible.
    var isLoaded = false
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
    init(chapter: String, index: Int, _ page: PageImage) {
        (self.chapter, self.index, sourceIndex, url, cacheName, isDirect) = (chapter, index, index, URL(string: page.url), page.cacheName, page.isDirect)
    }
    static func == (a: ReaderPage, b: ReaderPage) -> Bool { a === b }
    func hash(into hasher: inout Hasher) { hasher.combine(ObjectIdentifier(self)) }
}
