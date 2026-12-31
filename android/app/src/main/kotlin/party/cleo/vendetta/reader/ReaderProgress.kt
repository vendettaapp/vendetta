package party.cleo.vendetta.reader

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.DeviceLoad
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.app.usesTalkBack
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.PageLocation
import party.cleo.vendetta.core.ReaderBackground
import party.cleo.vendetta.core.SessionUpdate
import party.cleo.vendetta.core.ReaderTransition
import party.cleo.vendetta.core.ReadingSession
import party.cleo.vendetta.core.SessionConditions
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings

/** Runs all writes in order, off the main thread. */
val writeDispatcher = Dispatchers.IO.limitedParallelism(1)

private val now get() = SystemClock.elapsedRealtime() / 1000.0
/** The session with the current conditions. They are compared before every call that depends on them, so it never uses old ones. */
val ReaderModel.updatedSession: ReadingSession get() {
    val current = SessionConditions(
        options, isPrivate, Connection.isExpensive, downloadsNextChapters = AppSettings.options.downloadAheadCount > 0u, isLocked = AppLock.isLocked, tracking = libraryEntry?.tracking,
    )
    if (current != sessionConditions) {
        sessionConditions = current
        session.setConditions(current)
    }
    return session
}

/** Does what the session asks for. */
private fun ReaderModel.handle(update: SessionUpdate) {
    hasCountedProgress = update.hasCountedProgress
    if (update.endsWayBack) returnPosition = null
    for (progressUpdate in update.progressUpdates) app.scope.launch(writeDispatcher) { logErrors { app.core.recordReading(tracker, item, progressUpdate.progress, progressUpdate.seconds) } }
    update.finishedChapter?.let(::chapter)?.let { finishChapter(it.chapter, update.hasFinishedNewest) }
    if (update.shouldDownloadNext) app.scope.launch {
        val current = current.id
        withContext(writeDispatcher) { logErrors { app.core.downloadAhead(tracker, item, chapters, current) } }
        app.downloads.run("the next chapters are downloaded while reading")
    }
    if (update.shouldOpenNext) openNeighbor(current, isNext = true)
}
private fun ReaderModel.finishChapter(chapter: Chapter, isNewest: Boolean) = app.scope.launch {
    // Waits until the last pages are saved.
    failure {
        val completion = withContext(writeDispatcher) { app.core.finishChapter(tracker, item, chapter, isNewest) }
        // The server of the source learns about it now, not only when the reader is closed.
        app.downloads.run("a chapter is finished")
        if (completion.isSaved) {
            app.librariesChanged()
            updateHistory()
        }
        app.offerUndo(completion.undo)
        completionChapter = chapter.takeIf { completion.canComplete }
        completion.prompt?.let(::showNotice)
    }?.tell()
}

fun ReaderModel.startReading(chapter: ReaderChapter) {
    val start = updatedSession.start(chapter.sessionChapter, startPosition, now)
    page = start.position.page.toInt()
    lastPage = page
    offset = start.position.pageOffset
    startPosition = null
    isReading = false
    reloadToken += 1
    loadAround(listOf(chapter.pages[page]))
    handle(start.update)
}

/** The visible point of a page, from 0 to 1. */
fun ReaderModel.visibleCenter(page: ReaderPage) = session.visibleCenter(page.location, offset)

// parity: reader.opening
/** `lastPage` is the last one if two pages are side by side. */
fun ReaderModel.pageReached(page: ReaderPage, offset: Double, lastPage: ReaderPage = page) {
    // The page may have been hidden while it was visible.
    val chapter = chapter(page.chapter)?.takeIf { it.pages.getOrNull(page.index) === page } ?: return
    this.offset = offset
    this.lastPage = lastPage.index
    val isElsewhere = chapter !== current || page.index != this.page || isAtTransition
    if (!isElsewhere && hasCountedProgress) return
    if (isElsewhere) {
        // parity: reader.chapter-names
        if (chapter !== current) {
            options.chapterStartNotice(mode, chapter.chapter.name, current.sourceChapter?.group, chapter.sourceChapter?.group)?.let(::showNotice)
        }
        current = chapter
        this.page = page.index
        isAtTransition = false
        updatePaperColor(page)
    }
    handle(updatedSession.pageReached(page.location, offset, page.heightRatio?.toDouble(), now))
}

/** Has to be called for a new page, and again when its image is loaded. */
fun ReaderModel.updatePaperColor(page: ReaderPage) {
    if (options.background != ReaderBackground.PAGE || current.pages.getOrNull(this.page) !== page) return
    // Both halves of a split page have the same color.
    val neighbor = neighbor(page)
    PageRegion.entries.firstNotNullOfOrNull { loader.cachedPage(page, renderOptions(it, neighbor))?.paperColor }?.let { paperColor = it }
}

fun ReaderModel.transitionReached(transition: ReaderTransition) {
    if (!isAtTransition) {
        isAtTransition = true
        session.transitionReached()
    }
    // This is past the last page, even if some of the page was never visible.
    chapter(transition.before)?.pages?.lastOrNull()?.let(::pageEndSeen)
    transitionShown(transition)
}

/** Has to be called when a transition gets visible. Loads the chapter behind it. */
fun ReaderModel.transitionShown(transition: ReaderTransition) {
    if (transition.after == null) chapter(transition.before)?.let { openNeighbor(it, isNext = true) }
    if (transition.before == null) chapter(transition.after)?.let { openNeighbor(it, isNext = false) }
}

/** Loads the visible pages, and the ones that the session expects next. */
fun ReaderModel.loadAround(visiblePages: List<ReaderPage>) {
    val firstPage = visiblePages.firstOrNull() ?: return
    val plan = updatedSession.loadPlan(firstPage.location, visiblePages.last().location, now, DeviceLoad.isHigh)
    fun pages(locations: List<PageLocation>) = locations.mapNotNull { chapter(it.chapter)?.pages?.getOrNull(it.page.toInt()) }
    loader.spreadDetectionRatio = options.spreadDetectionRatio(mode)
    loader.load(pages(plan.pages), pages(plan.pagesToDecode).associateWith { renderOptions(neighbor = neighbor(it)) })
}

// parity: reader.missing-pages
/** Has to be called when the end of a loaded or missing page was visible. */
fun ReaderModel.pageEndSeen(page: ReaderPage) {
    val chapter = chapter(page.chapter) ?: return
    if (page !== chapter.pages.lastOrNull() || !page.isSettled || chapter.pages.none { it.isLoaded }) return
    checkRepeatedParts(chapter)
    if (chapter.isFinished) return
    handle(updatedSession.markEndSeen(chapter.id, now))
    chapter.isFinished = session.isFinished(chapter.id)
}

/** Moves to a page from the slider or the thumbnails. */
fun ReaderModel.scrubTo(index: Int) {
    val page = current.pages.getOrNull(index) ?: return
    if (index == this.page && !isAtTransition) return
    returnPosition = jumpStart
    isReading = false
    session.startSkimming()
    viewer?.goTo(page, 0.0)
}

fun ReaderModel.continueReading() {
    isReading = true
    session.stopSkimming()
    recordInteraction()
}

/** Has to be called when the user moved the pages. */
fun ReaderModel.userMovedPages() {
    continueReading()
    if (showsControls && !isScrubbing && !usesTalkBack) showsControls = false
}

/** Saves the current position. */
fun ReaderModel.saveProgress() { if (current.isReady) handle(updatedSession.pause(offset, now)) }

/** Has to be called when the app is in front again. The time in between doesn't count as reading. */
fun ReaderModel.resume() = session.resume(now)

/** Has to be called when the app lock is opened. Nothing counts as read before. */
fun ReaderModel.appUnlocked() {
    handle(updatedSession.unlock(now))
    openChapters.forEach { it.isFinished = session.isFinished(it.id) }
}
