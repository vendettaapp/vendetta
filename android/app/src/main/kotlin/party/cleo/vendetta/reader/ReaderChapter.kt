package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Job
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterLookup
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PageRebuilder
import party.cleo.vendetta.core.SessionChapter
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink

/** A chapter in the reader, open or still loading. */
class ReaderChapter(val chapter: Chapter) {
    sealed interface State {
        data object Loading : State
        class Failed(val error: CoreException) : State
        /** No source has a chapter that clearly matches, so the user picks one. */
        data object Unmatched : State
        data object Ready : State
    }

    var state by mutableStateOf<State>(State.Loading)
    var pages by mutableStateOf(emptyList<ReaderPage>())
    /** The images from the source. Most of the time, each is a page. */
    var images = emptyList<ReaderPage>()
    /** Knows which parts of the images are a page. */
    var rebuilder: PageRebuilder? = null
    var rebuildTask: Job? = null
    /** Everything that the loader may work on. */
    val loadedPages get() = images + allPages.filter { it.pieces.isNotEmpty() }
    /** All pages, with the hidden ones. */
    var allPages = emptyList<ReaderPage>()
    /** All pages that aren't hidden, but at least one. */
    val visiblePages get() = allPages.filter { it.isVisible }.ifEmpty { allPages.take(1) }
    /** The number of pages, with the hidden ones. 0 while more of them may be found. */
    var sourcePageCount = 0
    /** The chapters of the source that was asked last. */
    var lookup by mutableStateOf<ChapterLookup?>(null)
    /** The source of the pages. It is tried first when the chapter loads again. */
    var link by mutableStateOf<SourceLink?>(null)
    var sourceChapter by mutableStateOf<SourceChapter?>(null)
    /** All versions of the chapter on its source, if there are several. */
    var releases by mutableStateOf(emptyList<SourceChapter>())
    /** The website of the chapter. Set shortly after the chapter is open. */
    var url by mutableStateOf<String?>(null)
    /** The end was read, so the session needs no further reports. */
    var isFinished = false
    /** Whether its end was compared with other chapters. */
    var isEndCompared = false
    /** The pages are from the cache, and the source is asked again meanwhile. */
    var isCachedVersion = false
    /** The user picked the source's chapter, so a download may be another chapter. */
    var isMatchedByUser = false
    /** Opened by going back to its last page. Its end is visible then, but wasn't read. */
    var wasEnteredFromEnd = false
    var loadTask: Job? = null
    fun cancelTasks() {
        loadTask?.cancel()
        rebuildTask?.cancel()
    }

    val id get() = chapter.id
    val isReady get() = state == State.Ready
    val isLoading get() = state == State.Loading
    /** The chapter as the core's session needs it. */
    val sessionChapter get() = SessionChapter(id, pages.map { it.sourceIndex.toUInt() }, sourcePageCount.toUInt(), wasEnteredFromEnd, rebuilder)
}
