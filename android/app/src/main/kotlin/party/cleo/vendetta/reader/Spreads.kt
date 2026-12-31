package party.cleo.vendetta.reader

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import kotlin.math.roundToInt
import party.cleo.vendetta.core.LongStripWidePages
import party.cleo.vendetta.core.PageMetrics
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.ReaderFrame
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ReaderPart
import party.cleo.vendetta.core.ReaderTransition
import party.cleo.vendetta.core.ScreenInsets
import party.cleo.vendetta.core.ScreenRect
import party.cleo.vendetta.core.SpreadLayout
import party.cleo.vendetta.core.WidePageOption
import party.cleo.vendetta.core.WidePages
import party.cleo.vendetta.core.groupIntoSpreads
import party.cleo.vendetta.core.layOutSpread
import party.cleo.vendetta.core.otherWidePageOptions

/** What is shown at once in the paged modes. */
sealed interface Spread {
    data class Page(val page: ReaderPage, val region: PageRegion = PageRegion.WHOLE)
    /** One page, half of one, or two next to each other in reading order. */
    data class Pages(val pages: List<Page>) : Spread
    data class Transition(val transition: ReaderTransition) : Spread

    fun has(page: ReaderPage?) = this is Pages && pages.any { it.page === page }
}

private fun ReaderModel.metrics(chapter: ReaderChapter) =
    chapter.pages.map { PageMetrics(it.heightRatio?.toDouble(), isUnpaired = it in unpairedPages, isDoubleSpread = it.isDoubleSpread == true, widePageChoice = it.widePageChoice) }

fun ReaderModel.spreads(frame: ReaderFrame): List<Spread> = parts.flatMap { part ->
    when (part) {
        is ReaderPart.Transition -> listOf(Spread.Transition(part.transition))
        is ReaderPart.Pages -> {
            val chapter = openChapters[part.chapter.toInt()]
            groupIntoSpreads(metrics(chapter), options, mode, frame).map { pages -> Spread.Pages(pages.map { Spread.Page(chapter.pages[it.page.toInt()], it.region) }) }
        }
    }
}

// parity: reader.wide-in-strips
/** The regions of the wide pages in a long strip that are split or rotated. */
fun ReaderModel.regionsInLongStrip(): Map<ReaderPage, PageRegion> =
    if (options.longStripWidePages == LongStripWidePages.WHOLE) emptyMap()
    else spreads(NoFrame).filterIsInstance<Spread.Pages>().flatMap { it.pages }.filter { it.region != PageRegion.WHOLE }.associate { it.page to it.region }

/** The groups of a long strip don't depend on the window. */
private val NoFrame = ReaderFrame(0.0, 0.0, 1.0, null)

// parity: reader.wide-page
/** The other ways to show a wide page. Empty for all other pages, and in long strips. */
fun ReaderModel.otherOptions(page: ReaderPage): List<WidePageOption> {
    val chapter = chapter(page.chapter) ?: return emptyList()
    return otherWidePageOptions(metrics(chapter), page.index.toUInt(), options, mode, viewer?.frame ?: NoFrame)
}
/** Shows a wide page in another way, at one of its halves if it is split. */
fun ReaderModel.show(page: ReaderPage, option: WidePageOption) {
    page.widePageChoice = option.choice
    viewer?.goTo(page, if (option.isSecondHalf) 1.0 else 0.0)
}

/** A key for the pager, which can only save simple types. */
val Spread.name
    get() = when (this) {
        is Spread.Pages -> pages.joinToString { "${it.page.chapter} ${it.page.sourceIndex} ${it.region}" }
        is Spread.Transition -> "$transition"
    }

/** Where the pages of a spread are, from left to right: [corner] and [frame] are the part of the window that they use, and the rest is in the picture without zoom. */
class SpreadPlaces(val corner: Offset, val frame: Size, val layout: SpreadLayout, val lefts: List<Int>, val widths: List<Int>, val size: Size)

/** Lays out pages next to each other, clear of the fold and of the camera. */
fun List<Spread.Page>.layOut(window: ReaderWindow, options: ReaderOptions): SpreadPlaces {
    val ratios = map { it.page.heightRatio(it.region).toDouble() }
    val originalHeight = mapNotNull { it.page.size?.height?.toDouble() }.maxOrNull()
    val widePages = if (any { it.page.widePageChoice != null }) WidePages.WHOLE else options.widePages
    fun places(frame: ReaderFrame, corner: Offset): SpreadPlaces {
        val layout = layOutSpread(ratios, originalHeight, frame, options.pageFit(frame.width, frame.height), widePages)
        val widths = ratios.map { (layout.height / it.coerceAtLeast(0.01)).roundToInt() }
        val lefts = layout.fold?.pageLefts?.map { it.roundToInt() } ?: widths.runningFold(0, Int::plus).dropLast(1)
        return SpreadPlaces(corner, Size(frame.width.toFloat(), frame.height.toFloat()), layout, lefts, widths, Size((layout.fold?.width?.roundToInt() ?: widths.sum()).toFloat(), layout.height.roundToInt().toFloat()))
    }
    val whole = places(window.frame, Offset.Zero)
    val left = (whole.frame.width - whole.size.width) / 2.0
    val top = (whole.frame.height - whole.size.height) / 2.0
    val insets = window.insets(ScreenRect(left + whole.lefts.first(), top, left + whole.lefts.last() + whole.widths.last(), top + whole.size.height))
    return if (insets == ScreenInsets(0.0, 0.0, 0.0, 0.0)) whole else places(window.frame.without(insets), Offset(insets.left.toFloat(), insets.top.toFloat()))
}
