package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.OfflineChapter
import party.cleo.vendetta.core.ChapterLookup
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.OpenedChapter
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderNotice
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink

fun ReaderModel.next(chapter: Chapter) = session.nextChapter(chapter.id, options.skipsRead, libraryEntry?.tracking)?.let { chapters[it.toInt()] }
fun ReaderModel.previous(chapter: Chapter) = session.previousChapter(chapter.id, options.skipsRead, libraryEntry?.tracking)?.let { chapters[it.toInt()] }
fun ReaderModel.isRead(chapter: Chapter) = session.isRead(chapter.id, libraryEntry?.tracking)
fun ReaderModel.chapter(id: String?) = openChapters.firstOrNull { it.id == id }

/** Opens a chapter, or returns to it if it is loaded. */
fun ReaderModel.open(chapter: Chapter) {
    isReading = false
    returnPosition = null
    val openChapter = chapter(chapter.id)?.takeIf { it.isReady }
    val viewer = viewer
    if (openChapter != null && viewer != null) {
        session.returnToChapter(chapter.id)
        viewer.goTo(openChapter.pages.first(), 0.0)
    } else showFromStart(ReaderChapter(chapter))
}

/** Opens a chapter from the chapter list, with a way back. */
// parity: reader.back
fun ReaderModel.jump(chapter: Chapter) {
    val jumpStart = returnPosition ?: currentReturnPosition
    open(chapter)
    returnPosition = jumpStart
}

val ReaderModel.currentReturnPosition get() = if (current.isReady) ReturnPosition(current.chapter, page, sourceIndex(page), current.sourcePageCount, offset) else null

/** Whether the way back would lead to the current page. It is hidden then. */
val ReaderModel.isAtReturnPosition get() = returnPosition?.chapter?.id == current.id && returnPosition?.page == page

/** Returns to the position before the last jump. */
fun ReaderModel.goBack() {
    val position = returnPosition ?: return
    val viewer = viewer
    val target = chapter(position.chapter.id)?.takeIf { it.isReady && it.sourcePageCount == position.sourcePageCount }
    isReading = false
    returnPosition = null
    if (target != null && viewer != null) {
        session.startSkimming()
        // The page may be hidden by now.
        viewer.goTo(target.pages.firstOrNull { it.sourceIndex >= position.sourceIndex } ?: target.pages.last(), position.offset)
    } else showFromStart(ReaderChapter(position.chapter), ReadingPosition(position.sourceIndex.toUInt(), position.sourcePageCount.toUInt(), position.offset))
}

private fun ReaderModel.showFromStart(chapter: ReaderChapter, position: ReadingPosition? = null) {
    saveProgress()
    lastGroup = currentGroup
    startPosition = position
    isAutomatic = false
    scheduleAutomaticStop()
    openChapters.forEach { it.loadTask?.cancel() }
    loader.cancel(openChapters.flatMap { it.allPages })
    current = chapter
    openChapters = listOf(chapter)
    isAtTransition = false
    page = 0
    lastPage = 0
    offset = 0.0
    load(chapter)
}

fun ReaderModel.retry(chapter: ReaderChapter) = load(chapter)

/** Other sources for the chapter of a page. Empty for a download. */
fun ReaderModel.otherSources(page: ReaderPage): List<SourceLink> {
    val link = chapter(page.chapter)?.link
    return if (page.url == null || link == null) emptyList() else links - link
}

/** Continues at the same page from another source. */
// parity: reader.keep-source
fun ReaderModel.switchSource(link: SourceLink) {
    if (link != preferredLink) showNotice(ReaderNotice.SourceChanged(link))
    links = listOf(link) + (links - link)
    pickedLink = link
    showFromStart(ReaderChapter(current.chapter).also { it.link = link }, currentPosition)
}
/** Opens the chapter again at the same page. Pages that a download lacks can only come from its source. */
fun ReaderModel.loadMissingPages() = showFromStart(ReaderChapter(current.chapter).also { it.link = current.link }, currentPosition)
/** The position to continue at when the chapter is loaded again, or from another source. */
private val ReaderModel.currentPosition get() = if (current.isReady) ReadingPosition(sourceIndex(page).toUInt(), current.sourcePageCount.toUInt(), offset) else startPosition

// parity: reader.releases
fun ReaderModel.openRelease(release: SourceChapter) { if (release != current.sourceChapter) matchChapter(release, current, currentPosition) }
/** Saves the match and loads the chapter again. Without `position` it starts at the first page, as the pages were from another chapter. */
fun ReaderModel.matchChapter(picked: SourceChapter, chapter: ReaderChapter, position: ReadingPosition? = null) {
    val link = chapter.link ?: return
    chapterToMatch = null
    try { app.core.chooseSourceChapter(tracker, item.id, link, chapter.chapter, picked) } catch (e: CoreException) {
        chapter.state = ReaderChapter.State.Failed(e)
        return
    }
    chapter.isMatchedByUser = true
    if (!chapter.isReady) return retry(chapter)
    val newChapter = ReaderChapter(chapter.chapter)
    newChapter.link = link
    newChapter.isMatchedByUser = true
    showFromStart(newChapter, position ?: ReadingPosition(0u, 0u, 0.0))
}

fun ReaderModel.load(chapter: ReaderChapter) {
    chapter.loadTask?.cancel()
    chapter.state = ReaderChapter.State.Loading
    chapter.loadTask = readerScope.launch {
        failure { loadPages(chapter) }?.let { chapter.state = ReaderChapter.State.Failed(it) }
        if (chapter === current && openChapters.size == 1) {
            if (chapter.state == ReaderChapter.State.Unmatched) chapterToMatch = chapter
            if (chapter.isReady) startReading(chapter)
        } else if (chapter.isReady) session.addChapter(chapter.sessionChapter)
        if (chapter.isCachedVersion) refreshPageUrls(chapter)
        chapter.url = app.runInBackground { chapterWebsite(chapter.chapter, chapter.link, chapter.sourceChapter) }
    }
}

// parity: reader.keeps
suspend fun ReaderModel.loadPages(chapter: ReaderChapter) {
    val order = chapter.link?.let { link -> listOf(link) + (links - link) } ?: links
    var offlineChapter: OfflineChapter? = null
    // An error here isn't shown, as the source can still have the chapter.
    failure { offlineChapter = app.runInBackground { offlineChapter(tracker, item.id, chapter.id, order, pickedLink, chapter.isMatchedByUser) } }
    when (val result = offlineChapter) {
        is OfflineChapter.Downloaded -> showPages(chapter, result.link, result.source, result.files.mapIndexed { index, file -> ReaderPage(chapter.id, index, file) })
        is OfflineChapter.Cached -> {
            val pages = result.pages.mapIndexed { index, page -> ReaderPage(chapter.id, index, page) }
            val firstIndex = if (chapter.wasEnteredFromEnd) pages.lastIndex else session.startingPosition(chapter.id, pages.size.toUInt(), startPosition.takeIf { chapter === current }).page.toInt()
            // With the first page in the cache, the chapter opens at once. If the source fails, any cached page is enough.
            if (!loader.isCached(pages[firstIndex])) {
                val error = failure { openFromSources(chapter, order) } ?: return
                if (pages.none(loader::isCached)) throw error
            }
            chapter.isCachedVersion = true
            showPages(chapter, result.link, result.source, pages)
            app.scope.launch { PageFiles.markAsUsed(pages.map { it.cacheName }) }
        }
        null -> openFromSources(chapter, order)
    }
}
private suspend fun ReaderModel.showPages(chapter: ReaderChapter, link: SourceLink, sourceChapter: SourceChapter, pages: List<ReaderPage>) {
    app.runInBackground { startChapter(tracker, item.id, chapter.chapter, link, sourceChapter, isPrivate) }?.let(session::setRemoteProgress)
    chapter.link = link
    chapter.sourceChapter = sourceChapter
    chapter.allPages = pages
    chapter.sourcePageCount = pages.size
    loadPageMarks(chapter)
    chapter.pages = chapter.visiblePages
    chapter.pages.forEachIndexed { index, page -> page.index = index }
    // The mode has to be known first. Otherwise a long strip would open in the paged mode and then switch.
    if (openChapters.size == 1) {
        loader.spreadDetectionRatio = options.spreadDetectionRatio(mode)
        loader.measureFirstPages(chapter.pages, waitsForDownload = options.mode == ReaderMode.AUTOMATIC && session.needsPageShapes())
    }
    chapter.state = ReaderChapter.State.Ready
}
/** The group of the current chapter, which is preferred for the next one. */
// parity: reader.same-group
private val ReaderModel.currentGroup get() = current.sourceChapter?.group ?: lastGroup
private suspend fun ReaderModel.openFromSources(chapter: ReaderChapter, order: List<SourceLink>) {
    when (val result = app.runInBackground { openChapter(tracker, item.id, chapter.chapter, order, currentGroup, isPrivate) }) {
        is OpenedChapter.Found -> {
            chapter.lookup = reuseLookup(result.lookup, result.link)
            chapter.releases = result.releases
            showPages(chapter, result.link, result.lookup.chapters[result.index.toInt()], result.pages.mapIndexed { index, page -> ReaderPage(chapter.id, index, page) })
        }
        is OpenedChapter.Partial -> showPages(chapter, result.link, result.source, result.files.mapIndexed { index, file -> ReaderPage(chapter.id, index, file) })
        is OpenedChapter.Unmatched -> {
            chapter.link = result.link
            chapter.lookup = result.lookup
            chapter.state = ReaderChapter.State.Unmatched
        }
    }
}
/** Loads new image URLs from the source. If the number of pages changed, it is another version, and the open pages stay. */
// parity: reader.addresses
suspend fun ReaderModel.refreshPageUrls(chapter: ReaderChapter) {
    val link = chapter.link ?: return
    var result: OpenedChapter? = null
    failure { result = app.runInBackground { openChapter(tracker, item.id, chapter.chapter, listOf(link), chapter.sourceChapter?.group, isPrivate) } }
    val found = result as? OpenedChapter.Found ?: return
    if (chapter !in openChapters || found.pages.size != chapter.allPages.size) return
    chapter.lookup = reuseLookup(found.lookup, link)
    chapter.sourceChapter = found.lookup.chapters[found.index.toInt()]
    chapter.releases = found.releases
    chapter.allPages.zip(found.pages) { page, image -> page.url = image.url }
    loader.urlsRenewed(chapter.allPages)
}

/** Shares one chapter list between the open chapters, as it can have thousands of entries. */
private fun ReaderModel.reuseLookup(lookup: ChapterLookup, link: SourceLink): ChapterLookup {
    val sharedLookup = openChapters.firstOrNull { it.link == link && it.lookup?.chapters == lookup.chapters }?.lookup ?: return lookup
    return lookup.copy(chapters = sharedLookup.chapters)
}

/** Loads the next chapter behind the last open one. */
fun ReaderModel.appendChapter(chapter: ReaderChapter) {
    val next = next(chapter.chapter)
    if (openChapters.last() !== chapter || next == null) return
    val nextChapter = ReaderChapter(next).also { it.link = pickedLink ?: chapter.link }
    openChapters = openChapters + nextChapter
    load(nextChapter)
}

fun ReaderModel.prependChapter(chapter: ReaderChapter) {
    val previous = previous(chapter.chapter)
    if (openChapters.first() !== chapter || previous == null) return
    val previousChapter = ReaderChapter(previous)
    previousChapter.link = pickedLink ?: chapter.link
    previousChapter.wasEnteredFromEnd = true
    openChapters = listOf(previousChapter) + openChapters
    load(previousChapter)
}

/** The index of a page among all pages of the source. */
fun ReaderModel.sourceIndex(page: Int) = current.pages.getOrNull(page)?.sourceIndex ?: page

/** Updates the pages of a chapter after some were hidden or shown again. */
fun ReaderModel.updateVisiblePages(chapter: ReaderChapter) {
    val pages = chapter.visiblePages
    if (pages == chapter.pages) return
    val currentIndex = sourceIndex(page)
    fun newIndex(sourceIndex: Int) = pages.indexOfFirst { it.sourceIndex >= sourceIndex }.let { if (it < 0) pages.lastIndex else it }
    chapter.pages = pages
    pages.forEachIndexed { index, page -> page.index = index }
    session.addChapter(chapter.sessionChapter)
    unpairedPages = unpairedPages - chapter.allPages.filter { !it.isVisible }.toSet()
    returnPosition?.let { if (it.chapter.id == chapter.id) returnPosition = it.copy(page = newIndex(it.sourceIndex)) }
    if (chapter === current) {
        page = newIndex(currentIndex)
        lastPage = page
    }
}

/** The transition after a chapter. Null if it has nothing to show. */
fun ReaderModel.transitionAfter(chapter: ReaderChapter): ReaderTransition? {
    val next = openChapters.getOrNull(openChapters.indexOf(chapter) + 1) ?: return ReaderTransition(chapter.id, null)
    val transition = options.chapterTransition(mode, missingChapterCount(chapter.chapter, next.chapter).toUInt(), next.isReady && chapter.isReady) ?: return null
    return ReaderTransition(chapter.id, next.id, transition)
}

val ReaderModel.leadingTransition: ReaderTransition?
    get() {
        val index = openChapters.indexOfFirst { it.isReady }
        val first = openChapters.getOrNull(index) ?: return null
        if (index > 0) return ReaderTransition(openChapters[index - 1].id, first.id)
        return if (previous(first.chapter) == null) null else ReaderTransition(null, first.id)
    }

/** The number of chapters missing from the tracker's list. Chapters that the settings skip aren't missing. */
fun ReaderModel.missingChapterCount(from: Chapter, to: Chapter) = session.missingChapterCount(from.id, to.id).toInt()
