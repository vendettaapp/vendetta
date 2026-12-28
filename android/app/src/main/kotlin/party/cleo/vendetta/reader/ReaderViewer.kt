package party.cleo.vendetta.reader

import party.cleo.vendetta.core.ChapterTransition

/** The transition between two chapters. A side is null if no chapter is open there. */
data class ReaderTransition(val before: String?, val after: String?, val shows: ChapterTransition = ChapterTransition.CARD) {
    /** Whether `other` is the same transition after another chapter was opened. */
    fun isSameTransition(other: ReaderTransition) = before != null && before == other.before || after != null && after == other.after
}

/** The pages that can be cropped together with a page, including itself, from top to bottom or left to right. */
class AdjacentPages(val pages: List<ReaderPage>, val isStacked: Boolean)

/** The view that shows the pages. The model moves it, and it reports its position to the model. */
interface ReaderViewer {
    /** [offset] is the point of the page to show in the middle of the screen. 0 shows the top of the page. */
    fun goTo(page: ReaderPage, offset: Double)
    fun turn(step: Int)
    fun adjacentPages(page: ReaderPage): AdjacentPages
    val isZoomed: Boolean
    /** Has to be called when the size of a page changes. */
    fun pageSizeChanged(page: ReaderPage)
}
