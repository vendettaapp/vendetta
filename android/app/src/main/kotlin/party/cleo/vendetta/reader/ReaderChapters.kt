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
import party.cleo.vendetta.core.OpenChapter
import party.cleo.vendetta.core.OpenedChapter
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderNotice
import party.cleo.vendetta.core.ReaderPart
import party.cleo.vendetta.core.ReaderTransition
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.ReturnPosition
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.sourceNotice
import party.cleo.vendetta.core.sourceOrder

// parity: reader.skip-filtered
fun ReaderModel.next(chapter: Chapter) =
    session.nextChapter(chapter.id, options.skipsRead, options.skipsFiltered, libraryEntry?.tracking)?.let { chapters[it.toInt()] }
fun ReaderModel.previous(chapter: Chapter) =
    session.previousChapter(chapter.id, options.skipsRead, options.skipsFiltered, libraryEntry?.tracking)?.let { chapters[it.toInt()] }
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
    val jumpStart = jumpStart
    open(chapter)
    returnPosition = jumpStart
}

/** Where the way back leads after the next jump. */
val ReaderModel.jumpStart get() = session.jumpStart(returnPosition, if (current.isReady) ReturnPosition(current.chapter, page.toUInt(), positionInSource) else null)

/** Whether the way back would lead to the current page. It is hidden then. */
val ReaderModel.isAtReturnPosition get() = returnPosition?.isAt(current.id, page.toUInt()) == true

/** Returns to the position before the last jump. */
fun ReaderModel.goBack() {
    val position = returnPosition ?: return
    val viewer = viewer
    val target = chapter(position.chapter.id)?.takeIf { it.isReady }
    val page = target?.let { position.pageIn(it.sessionChapter) }
    isReading = false
    returnPosition = null
    if (page != null && viewer != null) {
        session.startSkimming()
        viewer.goTo(target.pages[page.toInt()], position.position.pageOffset)
    } else showFromStart(ReaderChapter(position.chapter), position.position)
}

private fun ReaderModel.showFromStart(chapter: ReaderChapter, position: ReadingPosition? = null) {
    saveProgress()
    lastGroup = currentGroup
    startPosition = position
    isAutomatic = false
    scheduleAutomaticStop()
    openChapters.forEach { it.cancelTasks() }
    loader.cancel(openChapters.flatMap { it.loadedPages })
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
    return if (!page.isFromSource || link == null) emptyList() else links - link
}

/** Continues from another source, at the same page unless there is a [position]. */
// parity: reader.keep-source
fun ReaderModel.switchSource(link: SourceLink, position: ReadingPosition? = null) {
    links = sourceOrder(links, link)
    pickedLink = link
    untestedLink = link
    showFromStart(ReaderChapter(current.chapter).also { it.link = link }, position ?: currentPosition)
}
/** Says which source the pages are from after the user picked one. One that didn't answer isn't asked again for the next chapter. */
private fun ReaderModel.checkPickedSource(shown: SourceLink) {
    val picked = untestedLink ?: return
    untestedLink = null
    sourceNotice(picked, shown, preferredLink)?.let(::showNotice)
    if (picked == shown) return
    links = sourceOrder(links, shown)
    pickedLink = null
}
/** Opens the chapter again at the same page. */
fun ReaderModel.reopen() = showFromStart(ReaderChapter(current.chapter).also { it.link = current.link }, currentPosition)
/** The position to continue at when the chapter is loaded again, or from another source. */
private val ReaderModel.currentPosition get() = if (current.isReady) current.rebuilder?.inImages(positionInSource) ?: positionInSource else startPosition
/** The current position among all pages of the source. */
private val ReaderModel.positionInSource get() = ReadingPosition(sourceIndex(page).toUInt(), current.sourcePageCount.toUInt(), offset)

// parity: reader.releases
fun ReaderModel.openRelease(release: SourceChapter) { if (release != current.sourceChapter) matchChapter(release, current, currentPosition) }
/** Saves the match and loads the chapter again. Without `position` it starts at the first page, as the pages were from another chapter. */
fun ReaderModel.matchChapter(picked: SourceChapter, chapter: ReaderChapter, position: ReadingPosition? = null) {
    val link = chapter.link ?: return
    chapterToMatch = null
    comparison?.let { if (it.unmatchedChapters[link] === chapter) return it.match(picked, link) }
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
            if (chapter.isReady) {
                startReading(chapter)
                chapter.link?.let(::checkPickedSource)
            }
        } else if (chapter.isReady) session.addChapter(chapter.sessionChapter)
        if (chapter.isReady) rebuildPages(chapter)
        if (chapter.isCachedVersion) refreshPageUrls(chapter)
        chapter.url = app.runInBackground { chapterWebsite(chapter.chapter, chapter.link, chapter.sourceChapter) }
    }
}

// parity: reader.keeps
suspend fun ReaderModel.loadPages(chapter: ReaderChapter) {
    val order = sourceOrder(links, chapter.link)
    var offlineChapter: OfflineChapter? = null
    // An error here isn't shown, as the source can still have the chapter.
    failure { offlineChapter = app.runInBackground { offlineChapter(tracker, item.id, chapter.id, order, pickedLink, chapter.isMatchedByUser) } }
    when (val result = offlineChapter) {
        is OfflineChapter.Downloaded -> showPages(chapter, result.link, result.source, result.files.mapIndexed { index, file -> ReaderPage(chapter.id, index, file) })
        is OfflineChapter.Cached -> {
            val pages = result.pages.mapIndexed { index, page -> ReaderPage(chapter.id, index, page) }
            val firstIndex = session.firstPage(chapter.id, pages.size.toUInt(), startPosition.takeIf { chapter === current }, chapter.wasEnteredFromEnd).toInt()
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
    chapter.images = pages
    startRebuilding(chapter)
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
    if (chapter !in openChapters || found.pages.size != chapter.images.size) return
    chapter.lookup = reuseLookup(found.lookup, link)
    chapter.sourceChapter = found.lookup.chapters[found.index.toInt()]
    chapter.releases = found.releases
    chapter.images.zip(found.pages) { page, image -> page.url = image.url }
    loader.urlsRenewed(chapter.loadedPages)
}

/** Shares one chapter list between the open chapters, as it can have thousands of entries. */
private fun ReaderModel.reuseLookup(lookup: ChapterLookup, link: SourceLink): ChapterLookup {
    val sharedLookup = openChapters.firstOrNull { it.link == link && it.lookup?.chapters == lookup.chapters }?.lookup ?: return lookup
    return lookup.copy(chapters = sharedLookup.chapters)
}

/** Loads the chapter behind the last open one, or the one before the first. */
fun ReaderModel.openNeighbor(chapter: ReaderChapter, isNext: Boolean) {
    val index = updatedSession.chapterToOpen(openChapters.map { it.id }, chapter.id, isNext) ?: return
    val neighbor = ReaderChapter(chapters[index.toInt()])
    neighbor.link = pickedLink ?: chapter.link
    neighbor.wasEnteredFromEnd = !isNext
    openChapters = if (isNext) openChapters + neighbor else listOf(neighbor) + openChapters
    load(neighbor)
}

/** The index of a page among all pages of the source. */
fun ReaderModel.sourceIndex(page: Int) = current.pages.getOrNull(page)?.sourceIndex ?: page

/** Updates the pages of a chapter after some were hidden or shown again. */
fun ReaderModel.updateVisiblePages(chapter: ReaderChapter) {
    val pages = chapter.visiblePages
    if (pages == chapter.pages) {
        // The number of all pages may be known now.
        session.addChapter(chapter.sessionChapter)
        return
    }
    chapter.pages = pages
    pages.forEachIndexed { index, page -> page.index = index }
    val newPage = session.addChapter(chapter.sessionChapter)
    unpairedPages = unpairedPages - chapter.allPages.filter { !it.isVisible }.toSet()
    returnPosition?.let { position -> position.pageIn(chapter.sessionChapter)?.let { returnPosition = position.copy(page = it) } }
    if (chapter === current && newPage != null) {
        page = newPage.toInt()
        lastPage = page
    }
}

/** The open chapters and the transitions around them, as they follow each other. */
val ReaderModel.parts: List<ReaderPart>
    get() {
        // What is before the first chapter depends on the chapter list, which the session has, too.
        chapters
        return session.parts(openChapters.map { OpenChapter(it.id, it.isReady) }, options, mode, libraryEntry?.tracking)
    }

/** The index of the same transition in [items], after another chapter was opened. -1 if it was removed. */
fun <T> ReaderTransition.indexIn(items: List<T>, transition: (T) -> ReaderTransition?): Int {
    val transitions = items.mapIndexedNotNull { index, item -> transition(item)?.let { index to it } }
    return indexAmong(transitions.map { it.second })?.let { transitions[it.toInt()].first } ?: -1
}

/** The number of chapters missing from the tracker's list. Chapters that the settings skip aren't missing. */
fun ReaderModel.missingChapterCount(from: Chapter, to: Chapter) = session.missingChapterCount(from.id, to.id).toInt()
