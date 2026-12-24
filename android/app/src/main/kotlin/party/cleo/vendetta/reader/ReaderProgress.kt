package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.app.usesTalkBack
import party.cleo.vendetta.core.LeafPart
import party.cleo.vendetta.core.ReaderBackdrop
import party.cleo.vendetta.core.Reading
import party.cleo.vendetta.settings.AppSettings

/** Keeps writes in order, away from the main thread. */
val writer = Dispatchers.IO.limitedParallelism(1)

private val ReaderModel.savesData get() = !options.aheadOnMobile && Connection.isExpensive

fun ReaderModel.start(chapter: ReaderChapter) {
    val count = chapter.pages.size
    page = 0
    offset = 0.0
    val known = history[chapter.id]
    val last = place ?: known?.let { ReadingPlace(it.page.toInt(), it.pages.toInt(), it.offset) }
    if (last != null && (last.pages > 0 || last.page > 0)) {
        // Another source may cut the chapter differently. Other apps' backups don't say into how many pages.
        val isSame = last.pages == count || last.pages == 0
        val at = if (isSame) last.page else last.page * count / last.pages
        // What was read to the end starts over.
        if (place != null || at < count - 1 || known?.finished != true) {
            page = min(at, count - 1)
            offset = if (isSame) last.offset else 0.0
        }
    }
    place = null
    since = System.currentTimeMillis()
    isReading = false
    visit += 1
    look(listOf(chapter.pages[page]))
    prepareNext()
}

/** Near the end, the next chapter gets ready. */
private fun ReaderModel.prepareNext() {
    if (AppSettings.options.downloadsAhead > 0u && !isPrivate && current.id in begun && ahead != current.id) {
        ahead = current.id
        quietly { app.core.downloadAhead(tracker, item, chapters, current.id) }
        app.downloads.run()
    }
    if (options.loadsNextChapter && !savesData && current.pages.size - page <= max(options.ahead.toInt(), 5)) extendAfter(current)
}

/** The part of a page that is on screen, from 0 to 1. Of a page above the middle that is its end, of one below its start. */
fun ReaderModel.middle(page: ReaderPage): Double {
    fun order(chapter: String, page: Int) = opened.indexOfFirst { it.id == chapter } * 10_000 + page
    val distance = order(page.chapter, page.index) - order(current.id, this.page)
    return if (distance == 0) offset else if (distance < 0) 1.0 else 0.0
}

fun ReaderModel.reached(page: ReaderPage, offset: Double) {
    val chapter = chapter(page.chapter) ?: return
    // Hidden while it was in front.
    if (page !in chapter.pages) return
    val hasMoved = chapter !== current || page.index != this.page || isAtTurn
    if (chapter !== current) {
        remember()
        // Reading on from the chapter before is reading.
        if (isReading && opened.indexOf(chapter) > opened.indexOf(current)) begun += chapter.id
        current = chapter
    } else if (isReading && page.index != this.page) begun += chapter.id
    this.offset = offset
    if (page.index <= chapter.pages.size / 2) chapter.isFromEnd = false
    if (!hasMoved) return
    this.page = page.index
    isAtTurn = false
    findPaper(page)
    remember()
    prepareNext()
}

/** Also when the picture came after the page. */
fun ReaderModel.findPaper(page: ReaderPage) {
    if (options.backdrop != ReaderBackdrop.PAGE || current.pages.getOrNull(this.page) !== page) return
    // Halves of a page have the same paper.
    LeafPart.entries.firstNotNullOfOrNull { store.ready(page, treatment(it))?.paper }?.let { paper = it }
}

fun ReaderModel.reached(turn: ReaderTurn) {
    isAtTurn = true
    // Past the last page, whether or not all of it was on screen.
    chapter(turn.before)?.pages?.lastOrNull()?.let(::seen)
    see(turn)
}

/** As much was read as fits on the screen, which can be less than a page. */
// parity: reader.opening
fun ReaderModel.readOn() {
    if (!isReading || !begun.add(current.id)) return
    remember()
    prepareNext()
}

/** The place between chapters is on screen. */
fun ReaderModel.see(turn: ReaderTurn) {
    if (turn.after == null) chapter(turn.before)?.let(::extendAfter)
    if (turn.before == null) chapter(turn.after)?.let(::extendBefore)
}

/** Loads what is on screen, then what comes after it, then a little of what came before. */
fun ReaderModel.look(visible: List<ReaderPage>) {
    val all = opened.flatMap { it.pages }
    val start = all.indexOf(visible.firstOrNull())
    val end = all.indexOf(visible.lastOrNull())
    if (start < 0 || end < 0) return
    val ahead = all.drop(end + 1).take(if (savesData) 1 else options.ahead.toInt())
    store.want(visible + ahead + all.take(start).takeLast(2).reversed())
    val treatment = treatment()
    ahead.take(2).filter { store.ready(it, treatment) == null }.forEach { page -> app.scope.launch { failure { store.picture(page, treatment) } } }
}

/** The end of this page was on screen, with its picture there. */
fun ReaderModel.seen(page: ReaderPage) {
    val chapter = chapter(page.chapter) ?: return
    if (page.index != chapter.pages.lastIndex || !page.isLoaded || !isReading || chapter.isFinished || chapter.isFromEnd) return
    chapter.isFinished = true
    begun += chapter.id
    if (isPrivate) return
    remember(chapter, finished = true)
    app.scope.launch {
        var isEdited = false
        // Behind what was read.
        failure { isEdited = withContext(writer) { app.core.finishChapter(tracker, item, chapter.chapter) } }?.tell()
        if (isEdited) app.librariesEdited()
    }
}

/** Along the slider, or from the pictures of the pages. */
fun ReaderModel.skim(index: Int) {
    val page = current.pages.getOrNull(index) ?: return
    if (index == this.page && !isAtTurn) return
    isReading = false
    if (origin == null) origin = here()
    pager?.go(page, 0.0)
}

fun ReaderModel.goesOn() {
    isReading = true
    origin = null
    // Someone is there again.
    isAsleep = false
}

/** A finger moved the pages. */
fun ReaderModel.moved() {
    goesOn()
    if (showsControls && !isScrubbing && options.scrollHides && !usesTalkBack) showsControls = false
}

/** Writes down where the reader is. */
fun ReaderModel.remember() = remember(current, finished = false)

fun ReaderModel.remember(chapter: ReaderChapter, finished: Boolean) {
    if (chapter.id !in begun) return
    // Nobody looks at one page for longer; the phone was put down.
    val seconds = ((System.currentTimeMillis() - since) / 1000).coerceIn(0, 180).toUInt()
    since = System.currentTimeMillis()
    if (isPrivate || !chapter.isReady) return
    val last = chapter.pages.lastIndex
    // A short last page is never in the middle of the screen, but read all the same.
    val at = if (chapter !== current || chapter.isFinished && page >= last - 2) chapter.total - 1 else sourcePlace(page)
    val reading = Reading(
        chapter.id, chapter.chapter.name, at.toUInt(), if (chapter === current) offset else 0.0, chapter.total.toUInt(),
        finished || history[chapter.id]?.finished == true, 0,
    )
    history = history + (chapter.id to reading)
    app.scope.launch(writer) { quietly { app.core.recordReading(tracker, item, reading, seconds) } }
}

/** The app came back, and the time away wasn't reading. */
fun ReaderModel.resume() { since = System.currentTimeMillis() }
