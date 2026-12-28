package party.cleo.vendetta.reader

import androidx.compose.ui.geometry.Size
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.SpreadLayout
import party.cleo.vendetta.core.PageMetrics
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.LongStripWidePages
import party.cleo.vendetta.core.groupIntoSpreads
import party.cleo.vendetta.core.layOutSpread

/** What is shown at once in the paged modes. */
sealed interface Spread {
    data class Page(val page: ReaderPage, val region: PageRegion = PageRegion.WHOLE)
    /** One page, half of one, or two next to each other in reading order. */
    data class Pages(val pages: List<Page>) : Spread
    data class Transition(val transition: ReaderTransition) : Spread

    fun has(page: ReaderPage?) = this is Pages && pages.any { it.page === page }
}

fun ReaderModel.spreads(isSideways: Boolean): List<Spread> = buildList {
    leadingTransition?.let { add(Spread.Transition(it)) }
    for (chapter in openChapters.filter { it.isReady }) {
        val metrics = chapter.pages.map { PageMetrics(it.heightRatio?.toDouble(), isUnpaired = it in unpairedPages, isDoubleSpread = it.isDoubleSpread == true) }
        groupIntoSpreads(metrics, options, mode, isSideways).forEach { pages -> add(Spread.Pages(pages.map { Spread.Page(chapter.pages[it.page.toInt()], it.region) })) }
        transitionAfter(chapter)?.let { add(Spread.Transition(it)) }
    }
}

// parity: reader.wide-in-strips
/** The regions of the wide pages in a long strip that are split or rotated. */
fun ReaderModel.regionsInLongStrip(): Map<ReaderPage, PageRegion> =
    if (options.longStripWidePages == LongStripWidePages.WHOLE) emptyMap()
    else spreads(false).filterIsInstance<Spread.Pages>().flatMap { it.pages }.filter { it.region != PageRegion.WHOLE }.associate { it.page to it.region }

/** A key for the pager, which can only save simple types. */
val Spread.name
    get() = when (this) {
        is Spread.Pages -> pages.joinToString { "${it.page.chapter} ${it.page.sourceIndex} ${it.region}" }
        is Spread.Transition -> "$transition"
    }

/** The size of pages next to each other. */
fun List<Spread.Page>.layOut(viewport: Size, options: ReaderOptions): SpreadLayout {
    val (width, height) = viewport.width.toDouble() to viewport.height.toDouble()
    return layOutSpread(map { it.page.heightRatio(it.region).toDouble() }, mapNotNull { it.page.size?.height?.toDouble() }.maxOrNull(), width, height, options.pageFit(width, height), options.widePages)
}
