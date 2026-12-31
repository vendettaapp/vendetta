import Foundation
import VendettaCore

// parity: reader.hide-here
extension ReaderModel {
    /// Hides pages in this chapter only. All of `pages` have to be from the same chapter.
    func skipPages(_ pages: [ReaderPage]) {
        guard let chapter = pages.first.flatMap({ page in openChapters.first { $0.id == page.chapter } }) else { return }
        let currentPage = pages.first { chapter === current && $0.index == page }
        guard setSkipped(true, pages, of: chapter) else { return }
        showNotice(.pagesSkipped(chapter: chapter.id, pageCount: UInt32(chapter.sourcePageCount), pageIndices: pages.map { UInt32($0.sourceIndex) }, currentPage: currentPage.map { UInt32($0.sourceIndex) }))
    }
    /// Shows pages again, no matter how they were hidden.
    func restorePages(_ pages: [ReaderPage]) {
        guard let chapter = pages.first.flatMap({ page in openChapters.first { $0.id == page.chapter } }) else { return }
        let skippedPages = pages.filter(\.isSkipped)
        if !skippedPages.isEmpty { setSkipped(false, skippedPages, of: chapter) }
        let hashes = pages.filter(\.isEmpty).flatMap(\.erasedHashes)
        if !hashes.isEmpty { unhide(hashes) }
    }
    /// Whether the current page is shown alone, which shifts all pairs after it.
    // parity: reader.shift-pairs
    var isShifted: Bool { current.pages.indices.contains(page) && unpairedPages.contains(current.pages[page]) }
    func shiftPairs() {
        guard current.pages.indices.contains(page) else { return }
        let page = current.pages[page]
        guard setMark([page], of: current, .unpaired, isOn: !unpairedPages.contains(page)) else { return }
        if unpairedPages.remove(page) == nil { unpairedPages.insert(page) }
        viewer?.reload()
    }

    /// Loads which pages were skipped or unpaired in this version of the chapter.
    func loadPageMarks(_ chapter: ReaderChapter) {
        let marks = app.core.logErrors { try $0.pageMarks(tracker: tracker, series: item.id, chapter: chapter.id, pageCount: UInt32(chapter.sourcePageCount)) }
        for page in chapter.allPages { page.isSkipped = marks?.skipped.contains(UInt32(page.sourceIndex)) ?? false }
        unpairedPages = unpairedPages.filter { $0.chapter != chapter.id }.union(chapter.allPages.filter { marks?.unpaired.contains(UInt32($0.sourceIndex)) ?? false })
    }
    /// Marks these pages again after the user joined or split others, which changes the numbers of the pages.
    func restoreMarks(skipped: [ReaderPage], unpaired: [ReaderPage], of chapter: ReaderChapter) {
        let left = Set(chapter.allPages)
        let (skipped, unpaired) = (skipped.filter { left.contains($0) && !$0.isSkipped }, unpaired.filter { left.contains($0) && !unpairedPages.contains($0) })
        if !skipped.isEmpty { setSkipped(true, skipped, of: chapter) }
        guard !unpaired.isEmpty, setMark(unpaired, of: chapter, .unpaired, isOn: true) else { return }
        unpairedPages.formUnion(unpaired)
        viewer?.reload()
    }
    private func setMark(_ pages: [ReaderPage], of chapter: ReaderChapter, _ mark: PageMark, isOn: Bool) -> Bool {
        let indices = pages.map { UInt32($0.sourceIndex) }
        let isDone: Void? = app.core.showErrors {
            try $0.setPageMark(tracker: tracker, series: item.id, chapter: chapter.id, pageCount: UInt32(chapter.sourcePageCount), pageIndices: indices, mark: mark, isOn: isOn)
        }
        return isDone != nil
    }
    @discardableResult
    private func setSkipped(_ isSkipped: Bool, _ pages: [ReaderPage], of chapter: ReaderChapter) -> Bool {
        guard setMark(pages, of: chapter, .skipped, isOn: isSkipped) else { return false }
        for page in pages { page.isSkipped = isSkipped }
        updateVisiblePages(chapter)
        return true
    }
}
