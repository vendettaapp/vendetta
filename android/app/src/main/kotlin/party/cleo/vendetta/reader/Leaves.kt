package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.width
import androidx.compose.ui.geometry.Size
import kotlin.math.min
import party.cleo.vendetta.core.LeafPart
import party.cleo.vendetta.core.PageFit
import party.cleo.vendetta.core.PageShape
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.WidePages
import party.cleo.vendetta.core.arrangePages

/** What fills the screen at once. */
sealed interface Leaf {
    data class Piece(val page: ReaderPage, val part: LeafPart = LeafPart.WHOLE)
    /** One page, half of one, or two next to each other in reading order. */
    data class Pages(val pieces: List<Piece>) : Leaf
    data class Turn(val turn: ReaderTurn) : Leaf

    fun has(page: ReaderPage?) = this is Pages && pieces.any { it.page === page }
}

fun ReaderModel.leaves(isSideways: Boolean): List<Leaf> = buildList {
    leadingTurn?.let { add(Leaf.Turn(it)) }
    for (chapter in opened.filter { it.isReady }) {
        val shapes = chapter.pages.map { PageShape(it.shape?.toDouble(), standsAlone = it in alone) }
        arrangePages(shapes, options, mode, isSideways).forEach { pieces -> add(Leaf.Pages(pieces.map { Leaf.Piece(chapter.pages[it.page.toInt()], it.part) })) }
        turnAfter(chapter)?.let { add(Leaf.Turn(it)) }
    }
}

/** Pagers can only keep simple names. */
val Leaf.name
    get() = when (this) {
        is Leaf.Pages -> pieces.joinToString { "${it.page.chapter} ${it.page.place} ${it.part}" }
        is Leaf.Turn -> "$turn"
    }

/** How high these pages next to each other are, all of them the same. */
fun List<Leaf.Piece>.height(frame: Size, options: ReaderOptions): Float {
    // Width divided by height.
    val ratio = sumOf { 1.0 / it.page.shape(it.part) }.toFloat()
    val whole = min(frame.height, frame.width / ratio)
    return when (options.fit) {
        // A piece of a strip would be too narrow to read whole, so it scrolls instead.
        PageFit.SCREEN -> if (ratio < 1f / 3) frame.width / ratio
        else if (options.wide == WidePages.ZOOM && size == 1 && ratio > 1.1f && frame.height > frame.width) frame.height
        else whole
        PageFit.WIDTH -> frame.width / ratio
        PageFit.HEIGHT -> frame.height
        PageFit.ORIGINAL -> mapNotNull { it.page.size?.height }.maxOrNull()?.toFloat() ?: whole
    }
}
