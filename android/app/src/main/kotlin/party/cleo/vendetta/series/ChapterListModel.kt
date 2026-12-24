package party.cleo.vendetta.series

import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.Bookmark
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterFilter
import party.cleo.vendetta.core.ChapterView
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.DownloadBatch
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Reading
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.chapterComments
import party.cleo.vendetta.core.nextChapterExpected
import party.cleo.vendetta.reader.ReaderModel
import party.cleo.vendetta.settings.AppSettings

/** The chapters of the series on screen. */
class ChapterListModel(private val tracker: String, item: SeriesItem, info: SeriesInfo, val languages: List<String>, val sources: SourceLinks, private val app: AppModel) {
    private val core get() = app.core
    var item by mutableStateOf(item)
        private set
    /** Has which way it is read and whether it is for adults, which the reader needs to know. */
    var info by mutableStateOf(info)
        private set
    /** The page's own come after those that were kept, and can say more. */
    fun update(item: SeriesItem, info: SeriesInfo) {
        this.item = item
        this.info = info
    }

    var chapters by mutableStateOf<List<Chapter>?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    /** What `chapters` belongs to. */
    private var loaded by mutableStateOf<String?>(null)
    var filter by mutableStateOf(ChapterFilter.ALL)
    /** Goes up with every new list of chapters, and when a rule about groups changed. */
    private var changes by mutableIntStateOf(0)
    /** When the next one should come out. */
    var expected by mutableStateOf<String?>(null)
        private set
    val links get() = sources.all
    var opened by mutableStateOf<Chapter?>(null)
    /** The comments that are open. */
    var commented by mutableStateOf<PageRef?>(null)
    var showsOptions by mutableStateOf(false)
    /** The one to scroll to, and the one that is pointed at. */
    var wanted by mutableStateOf<String?>(null)
    var marked by mutableStateOf<String?>(null)
    /** Set while several chapters are being picked. */
    var selection by mutableStateOf<ChapterSelection?>(null)

    val language by derivedStateOf {
        AppSettings.changes
        core.quietly { chapterLanguage(languages) } ?: languages.firstOrNull().orEmpty()
    }

    /** How many could be fetched at once, such as the next ten. */
    fun batches(): List<DownloadBatch> = chapters?.takeIf { it.isNotEmpty() && links.isNotEmpty() }?.let { core.quietly { downloadBatches(tracker, item.id, it) } }.orEmpty()

    @Composable
    fun view(): ChapterView? {
        val all = chapters
        val isCurrent = all != null && loaded == language
        val tracking = app.library?.entry(item.id)?.tracking
        return remember(this, isCurrent, changes, AppSettings.changes, app.readings, tracking, filter, if (filter == ChapterFilter.DOWNLOADED) app.downloads.changes else 0) { if (isCurrent) core.quietly { chapterView(tracker, item.id, all, filter) } else null }
    }

    suspend fun load(force: Boolean = false) {
        val wanted = language
        error = null
        if (!force && loaded == wanted) return
        if (loaded != wanted) core.cachedChapters(tracker, item.id, wanted)?.let { cached ->
            show(cached.value, wanted)
            if (cached.ageSeconds < 60) return
        }
        val problem = failure {
            val found = app.ask { chapters(tracker, item.id, wanted) }
            if (wanted == language) show(found, wanted)
        }
        // An older list is better than none.
        if (loaded != wanted) error = problem
    }
    private fun show(found: List<Chapter>, language: String) {
        chapters = found
        expected = nextChapterExpected(found)
        loaded = language
        changes += 1
    }
    /** Another setting can change what chapters have, such as comments. */
    fun showAgain() { loaded?.let { language -> core.cachedChapters(tracker, item.id, language)?.let { show(it.value, language) } } }
    val downloads by derivedStateOf { app.downloads.states(tracker, item.id) }
    /** In reading order, whichever way the list goes. */
    fun download(picked: List<Chapter>) = app.downloads.add(chapters.orEmpty().asReversed().filter { it in picked }, item, tracker)
    fun removeDownload(chapter: Chapter) = app.downloads.remove(tracker, item.id, listOf(chapter.id))
    fun rulesChanged() { changes += 1 }

    fun bookmark(chapters: List<Chapter>, isOn: Boolean) {
        core.attempt { chapters.forEach { if (isOn) addBookmark(tracker, Bookmark(item, it.id, it.name, 0)) else removeBookmark(tracker, item.id, it.id) } }
        app.historyChanged()
    }
    /** On this device. Trackers keep one number, which "Mark as Read up to Here" sets. */
    fun mark(chapters: List<Chapter>) {
        core.attempt { markRead(tracker, item, chapters.map { Reading(it.id, it.name, 0u, 0.0, 0u, true, 0) }) }
        app.historyChanged()
    }
    fun unmark(chapters: List<Chapter>) {
        core.attempt { markUnread(tracker, item.id, chapters.map { it.id }) }
        app.historyChanged()
    }

    fun comment(site: CommentsProvider, chapter: Chapter) { commented = chapterComments(site.id, item.id, chapter) }

    /** Without a source, there are still the releases to look at. */
    fun open(chapter: Chapter, view: ChapterView, isPrivate: Boolean = false) {
        if (links.isEmpty()) {
            opened = chapter
            return
        }
        val readable = view.readable.toSet()
        app.read(ReaderModel(app, tracker, item, info.mature, info.reading, chapters.orEmpty().filter { it.id == chapter.id || it.id in readable }, links, chapter, isPrivate))
    }
}
