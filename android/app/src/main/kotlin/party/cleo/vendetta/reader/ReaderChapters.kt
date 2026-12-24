package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterLookup
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.OpenedChapter
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.settings.AppSettings

private fun ReaderModel.position(chapter: Chapter) = chapters.indexOfFirst { it.id == chapter.id }

fun ReaderModel.next(chapter: Chapter) = chapters.take(max(position(chapter), 0)).lastOrNull { !options.skipsRead || !isRead(it) }
fun ReaderModel.previous(chapter: Chapter) = position(chapter).takeIf { it >= 0 }?.let { place -> chapters.drop(place + 1).firstOrNull { !options.skipsRead || !isRead(it) } }
fun ReaderModel.isRead(chapter: Chapter) = history[chapter.id]?.finished == true || chapter.id !in unread && chapter.isRead(app.library?.entry(item.id)?.tracking)
fun ReaderModel.chapter(id: String?) = opened.firstOrNull { it.id == id }

/** Starts over at this chapter. */
fun ReaderModel.open(chapter: Chapter) {
    isReading = false
    origin = null
    // Closing it right away leaves it as it was, even when it was read before.
    begun -= chapter.id
    val ready = chapter(chapter.id)?.takeIf { it.isReady }
    val pager = pager
    if (ready != null && pager != null) pager.go(ready.pages.first(), 0.0) else restart(ReaderChapter(chapter))
}

/** From the list of chapters. */
// parity: reader.back
fun ReaderModel.jump(chapter: Chapter) {
    val from = origin ?: here()
    open(chapter)
    origin = from
}

fun ReaderModel.here() = if (current.isReady) ReaderOrigin(current.chapter, page, sourcePlace(page), current.total, offset) else null

/** The way back only shows while it leads somewhere else. */
val ReaderModel.isAtOrigin get() = origin?.chapter?.id == current.id && origin?.page == page

/** To where the last jump started. */
fun ReaderModel.goBack() {
    val to = origin ?: return
    val pager = pager
    val opened = chapter(to.chapter.id)?.takeIf { it.isReady && it.total == to.total }
    isReading = false
    origin = null
    if (opened != null && pager != null) {
        // It may have been hidden since.
        pager.go(opened.pages.firstOrNull { it.place >= to.place } ?: opened.pages.last(), to.offset)
    } else restart(ReaderChapter(to.chapter), ReadingPlace(to.place, to.total, to.offset))
}

private fun ReaderModel.restart(chapter: ReaderChapter, at: ReadingPlace? = null) {
    remember()
    place = at
    isAutomatic = false
    stopLater()
    opened.forEach { it.work?.cancel() }
    store.stop()
    current = chapter
    opened = listOf(chapter)
    isAtTurn = false
    page = 0
    offset = 0.0
    load(chapter)
}

fun ReaderModel.retry(chapter: ReaderChapter) = load(chapter)

/** Goes on at the same page from another source. */
fun ReaderModel.use(link: SourceLink) {
    links = listOf(link) + (links - link)
    chosen = link
    restart(ReaderChapter(current.chapter).also { it.link = link }, if (current.isReady) ReadingPlace(sourcePlace(page), current.total, offset) else place)
}

fun ReaderModel.pick(picked: SourceChapter, chapter: ReaderChapter) {
    val link = chapter.link ?: return
    choosing = null
    try { app.core.chooseSourceChapter(tracker, item.id, link, chapter.chapter, picked) } catch (e: CoreException) {
        chapter.state = ReaderChapter.State.Failed(e)
        return
    }
    chapter.isPicked = true
    if (!chapter.isReady) return retry(chapter)
    val again = ReaderChapter(chapter.chapter)
    again.link = link
    again.isPicked = true
    restart(again, ReadingPlace(0, 0, 0.0))
}

fun ReaderModel.load(chapter: ReaderChapter) {
    chapter.work?.cancel()
    chapter.state = ReaderChapter.State.Loading
    chapter.work = app.scope.launch {
        failure { find(chapter) }?.let { chapter.state = ReaderChapter.State.Failed(it) }
        if (chapter === current && opened.size == 1) {
            if (chapter.state == ReaderChapter.State.Unsure) choosing = chapter
            if (chapter.isReady) start(chapter)
        }
        chapter.address = app.ask { chapterWebsite(chapter.chapter, chapter.link, chapter.found) }
    }
}

suspend fun ReaderModel.find(chapter: ReaderChapter) {
    val order = chapter.link?.let { first -> listOf(first) + (links - first) } ?: links
    when (val opened = app.ask { openChapter(tracker, item.id, chapter.chapter, order, chosen, chapter.isPicked) }) {
        is OpenedChapter.Downloaded -> {
            chapter.link = opened.link
            chapter.found = opened.source
            chapter.pages = opened.files.mapIndexed { index, file -> ReaderPage(chapter.id, index, null, file) }
        }
        is OpenedChapter.Found -> {
            val found = opened.lookup.chapters[opened.index.toInt()]
            chapter.link = opened.link
            chapter.lookup = shared(opened.lookup, opened.link)
            chapter.found = found
            chapter.pages = opened.pages.mapIndexed { index, url -> ReaderPage(chapter.id, index, url, PageFiles.name(opened.link, found, index, opened.pages.size)) }
        }
        is OpenedChapter.Unsure -> {
            chapter.link = opened.link
            chapter.lookup = opened.lookup
            chapter.state = ReaderChapter.State.Unsure
            return
        }
    }
    chapter.total = chapter.pages.size
    chapter.state = ReaderChapter.State.Ready
}

/** One list for all chapters: it can have thousands of entries. */
private fun ReaderModel.shared(lookup: ChapterLookup, link: SourceLink): ChapterLookup {
    val same = opened.firstOrNull { it.link == link && it.lookup?.chapters == lookup.chapters }?.lookup ?: return lookup
    return lookup.copy(chapters = same.chapters)
}

/** Opens what comes after or before, so that reading can go on. */
fun ReaderModel.extendAfter(chapter: ReaderChapter) {
    val next = next(chapter.chapter)
    if (opened.last() !== chapter || next == null) return
    val new = ReaderChapter(next).also { it.link = chosen ?: chapter.link }
    opened = opened + new
    load(new)
}

fun ReaderModel.extendBefore(chapter: ReaderChapter) {
    val previous = previous(chapter.chapter)
    if (opened.first() !== chapter || previous == null) return
    val new = ReaderChapter(previous)
    new.link = chosen ?: chapter.link
    new.isFromEnd = true
    opened = listOf(new) + opened
    load(new)
}

/** Which page it is for the source. */
fun ReaderModel.sourcePlace(page: Int) = current.pages.getOrNull(page)?.place ?: page

/** Leaves out a page that looks like a hidden one. A chapter never becomes empty. */
fun ReaderModel.drop(page: ReaderPage) {
    val chapter = chapter(page.chapter) ?: return
    val index = chapter.pages.indexOf(page)
    if (chapter.pages.size < 2 || index < 0) return
    chapter.pages = chapter.pages - page
    chapter.pages.drop(index).forEach { it.moveUp() }
    alone = alone - page
    origin?.let { if (it.chapter.id == chapter.id && index < it.page) origin = it.copy(page = it.page - 1) }
    if (chapter === current) this.page = min(if (index < this.page) this.page - 1 else this.page, chapter.pages.lastIndex)
}

/** Everywhere, from now on. False when there is too little on it to know it by. */
// parity: reader.hide-page
suspend fun ReaderModel.hide(page: ReaderPage): Boolean {
    val hidden = store.look(page) ?: return false
    app.core.hidePage(hidden)
    drop(page)
    store.hide(hidden.look, opened.flatMap { it.pages })
    AppSettings.reload()
    return true
}

/** The places between chapters, which are left out where they have nothing to say. */
fun ReaderModel.turnAfter(chapter: ReaderChapter): ReaderTurn? {
    val next = opened.getOrNull(opened.indexOf(chapter) + 1) ?: return ReaderTurn(chapter.id, null)
    if (!options.showsTurns && next.isReady && chapter.isReady && missing(chapter.chapter, next.chapter) == 0) return null
    return ReaderTurn(chapter.id, next.id)
}

val ReaderModel.leadingTurn: ReaderTurn?
    get() {
        val index = opened.indexOfFirst { it.isReady }
        val first = opened.getOrNull(index) ?: return null
        if (index > 0) return ReaderTurn(opened[index - 1].id, first.id)
        return if (previous(first.chapter) == null) null else ReaderTurn(null, first.id)
    }

/** Whole chapters that the tracker's list skips. The ones the reader skips are in that list. */
fun ReaderModel.missing(from: Chapter, to: Chapter): Int {
    val first = position(from)
    val last = position(to)
    return if (last < 0) 0 else (last until first).sumOf { chapters[it + 1].missing(chapters[it]).toInt() }
}
