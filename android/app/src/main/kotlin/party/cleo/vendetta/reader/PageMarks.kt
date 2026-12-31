package party.cleo.vendetta.reader

import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.PageMark
import party.cleo.vendetta.core.ReaderNotice

/** Hides pages in this chapter only. All of [pages] have to be from the same chapter. */
// parity: reader.hide-here
fun ReaderModel.skipPages(pages: List<ReaderPage>) {
    val chapter = chapter(pages.firstOrNull()?.chapter) ?: return
    val currentPage = pages.firstOrNull { chapter === current && it.index == page }
    if (setSkipped(true, pages, chapter)) showNotice(ReaderNotice.PagesSkipped(chapter.id, chapter.sourcePageCount.toUInt(), pages.map { it.sourceIndex.toUInt() }, currentPage?.sourceIndex?.toUInt()))
}
/** Shows pages again, no matter how they were hidden. */
fun ReaderModel.restorePages(pages: List<ReaderPage>) {
    val chapter = chapter(pages.firstOrNull()?.chapter) ?: return
    val skippedPages = pages.filter { it.isSkipped }
    if (skippedPages.isNotEmpty()) setSkipped(false, skippedPages, chapter)
    val hashes = pages.filter { it.isEmpty }.flatMap { it.erasedHashes }
    if (hashes.isNotEmpty()) unhide(hashes)
}
/** Whether the current page is shown alone, which shifts all pairs after it. */
// parity: reader.shift-pairs
val ReaderModel.isShifted get() = current.pages.getOrNull(page) in unpairedPages
fun ReaderModel.shiftPairs() {
    val page = current.pages.getOrNull(page) ?: return
    val isOn = page !in unpairedPages
    if (setMark(listOf(page), current, PageMark.UNPAIRED, isOn)) unpairedPages = if (isOn) unpairedPages + page else unpairedPages - page
}

/** Loads which pages were skipped or unpaired in this version of the chapter. */
fun ReaderModel.loadPageMarks(chapter: ReaderChapter) {
    val marks = logErrors { app.core.pageMarks(tracker, item.id, chapter.id, chapter.sourcePageCount.toUInt()) }
    chapter.allPages.forEach { it.isSkipped = marks?.skipped?.contains(it.sourceIndex.toUInt()) ?: false }
    unpairedPages = unpairedPages.filter { it.chapter != chapter.id }.toSet() + chapter.allPages.filter { marks?.unpaired?.contains(it.sourceIndex.toUInt()) ?: false }
}
/** Marks these pages again after the user joined or split others, which changes the numbers of the pages. */
fun ReaderModel.restoreMarks(skipped: List<ReaderPage>, unpaired: List<ReaderPage>, chapter: ReaderChapter) {
    val lostSkipped = skipped.filter { it in chapter.allPages && !it.isSkipped }
    val lostUnpaired = unpaired.filter { it in chapter.allPages && it !in unpairedPages }
    if (lostSkipped.isNotEmpty()) setSkipped(true, lostSkipped, chapter)
    if (lostUnpaired.isNotEmpty() && setMark(lostUnpaired, chapter, PageMark.UNPAIRED, true)) unpairedPages = unpairedPages + lostUnpaired
}
private fun ReaderModel.setMark(pages: List<ReaderPage>, chapter: ReaderChapter, mark: PageMark, isOn: Boolean) =
    app.core.showErrors { setPageMark(tracker, item.id, chapter.id, chapter.sourcePageCount.toUInt(), pages.map { it.sourceIndex.toUInt() }, mark, isOn) } != null
private fun ReaderModel.setSkipped(isSkipped: Boolean, pages: List<ReaderPage>, chapter: ReaderChapter): Boolean {
    if (!setMark(pages, chapter, PageMark.SKIPPED, isSkipped)) return false
    pages.forEach { it.isSkipped = isSkipped }
    updateVisiblePages(chapter)
    return true
}
