package party.cleo.vendetta.reader

import party.cleo.vendetta.core.ReaderFrame

/** The pages that can be cropped together with a page, including itself, from top to bottom or left to right. */
class AdjacentPages(val pages: List<ReaderPage>, val isStacked: Boolean)

/** The view that shows the pages. The model moves it, and it reports its position to the model. */
interface ReaderViewer {
    /** [offset] is the point of the page to show in the middle of the screen. 0 shows the top of the page. */
    fun goTo(page: ReaderPage, offset: Double)
    fun turn(step: Int)
    fun adjacentPages(page: ReaderPage): AdjacentPages
    val isZoomed: Boolean
    /** The window for the pages. */
    val frame: ReaderFrame
    /** Has to be called when the size of a page changes. */
    fun pageSizeChanged(page: ReaderPage)
}
