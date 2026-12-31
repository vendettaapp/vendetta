package party.cleo.vendetta.series

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterListContent
import party.cleo.vendetta.core.ChapterListOptions
import party.cleo.vendetta.core.ChapterListItem
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.DownloadBatch
import party.cleo.vendetta.core.NamedChapter
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.chapterCommentsPage
import party.cleo.vendetta.reader.PageLoader
import party.cleo.vendetta.reader.ReaderModel
import party.cleo.vendetta.settings.AppSettings

/** The chapters of the series on screen. */
class ChapterListModel(val tracker: String, item: SeriesItem, info: SeriesInfo, val languages: List<String>, val sources: SourceLinks, private val app: AppModel) {
    private val core get() = app.core
    var item by mutableStateOf(item)
        private set
    /** Contains the reading direction and whether the series is for adults, which the reader needs to know. */
    var info by mutableStateOf(info)
        private set
    /** Replaces the cached details with those that the page of the series has loaded, which can say more. */
    fun update(item: SeriesItem, info: SeriesInfo) {
        this.item = item
        this.info = info
    }

    var chapters by mutableStateOf<List<Chapter>?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    /** What `chapters` belongs to. */
    private var loadedLanguage by mutableStateOf<String?>(null)
    // parity: chapters.stay-filtered
    private var optionChanges by mutableIntStateOf(0)
    /** Set while the list shows all chapters because of one that the filter leaves out. */
    private var ignoresFilter by mutableStateOf(false)
    /** Which chapters show, and in which order. Stays with the series. */
    val options: ChapterListOptions by derivedStateOf {
        AppSettings.revision
        optionChanges
        val stored = core.logErrors { chapterListOptions(tracker, item.id) } ?: AppSettings.options.chapterList
        if (ignoresFilter) stored.copy(chapterFilter = null) else stored
    }
    fun change(options: ChapterListOptions) {
        core.showErrors { setChapterListOptions(tracker, item.id, options) }
        ignoresFilter = false
        optionChanges += 1
    }
    /** Goes up with every new list of chapters, and when a rule about groups changed. */
    private var revision by mutableIntStateOf(0)
    /** When the next chapter should come out. */
    var expectedRelease by mutableStateOf<String?>(null)
        private set
    /** How many chapters came out that no linked source has. */
    var missingInSources by mutableStateOf<UInt?>(null)
        private set
    // parity: chapters.behind
    fun dismissMissingInSources() {
        val gap = missingInSources ?: return
        core.showErrors { setSeriesOptions(tracker, item.id, seriesOptions(tracker, item.id).copy(acknowledgedMissingCount = gap)) }
        missingInSources = null
    }
    /** The name of the source if it doesn't have the series anymore. */
    var sourceWithoutSeries by mutableStateOf<String?>(null)
        private set
    val links get() = sources.all
    var openedChapter by mutableStateOf<Chapter?>(null)
    /** The comments that are open. */
    var openComments by mutableStateOf<PageRef?>(null)
    var showsOptions by mutableStateOf(false)
    /** The chapter to scroll to, and the chapter that is highlighted. */
    var scrollTarget by mutableStateOf<String?>(null)
        private set
    var highlightedChapter by mutableStateOf<String?>(null)
    var highlightsTarget = true
        private set
    fun scrollTo(chapter: String, highlights: Boolean = true) {
        if (listed?.content?.items?.any { it.id == chapter } != true) ignoresFilter = true
        highlightsTarget = highlights
        scrollTarget = chapter
    }
    fun scrollFinished() { scrollTarget = null }
    /** Set while several chapters are being picked. */
    var selection by mutableStateOf<ChapterSelection?>(null)

    private var languageRevision by mutableIntStateOf(0)
    val language by derivedStateOf {
        AppSettings.revision
        languageRevision
        core.logErrors { chapterLanguage(tracker, item.id, languages) } ?: languages.firstOrNull().orEmpty()
    }
    // parity: chapters.language
    fun chooseLanguage(new: String, forAll: Boolean) {
        core.showErrors { setSeriesChapterLanguage(tracker, item.id, if (forAll) "" else new) } ?: return
        if (forAll) AppSettings.update { it.copy(chapterLanguage = new) }
        languageRevision += 1
    }

    /** The choices for downloading several chapters at once, such as the next ten. */
    fun batches(): List<DownloadBatch> = chapters?.takeIf { it.isNotEmpty() && links.isNotEmpty() }?.let { core.logErrors { downloadBatches(tracker, item.id, it) } }.orEmpty()

    /** The chapter list that the core has built, with the chapters that it is for, because both change together. */
    class LoadedList(val content: ChapterListContent, chapters: List<Chapter>, val language: String, val options: ChapterListOptions) {
        val chaptersById = chapters.associateBy { it.id }
        fun olderUnread(than: ChapterListItem) = content.unreadIds.takeLast(than.olderUnreadCount.toInt()).mapNotNull(chaptersById::get)
    }
    private var lastLoaded by mutableStateOf<LoadedList?>(null)
    /** The last list, until a new one is ready. Lists in another language don't count. */
    val listed get() = lastLoaded?.takeIf { it.language == language }

    /** Builds the chapter list again on a background thread whenever something changed. Has to be part of every screen that shows the list. */
    @Composable
    fun ObserveUpdates() {
        val all = chapters
        val (language, options) = language to options
        val isCurrent = all != null && loadedLanguage == language
        val tracking = app.library?.entry(item.id)?.tracking
        LaunchedEffect(this, isCurrent, revision, AppSettings.revision, app.historyRevision, tracking, options, if (options.dependsOnDownloads()) app.downloads.revision else 0) {
            if (!isCurrent) return@LaunchedEffect
            val problem = failure { lastLoaded = app.runInBackground { LoadedList(chapterList(tracker, item.id, all, options), all, language, options) } } ?: return@LaunchedEffect
            problem.log()
            if (listed == null) error = problem
        }
    }

    suspend fun load(force: Boolean = false) {
        val requestedLanguage = language
        val hasFailed = error != null
        error = null
        if (!force && loadedLanguage == requestedLanguage) {
            // They are here, but what the core makes of them wasn't.
            if (hasFailed) revision += 1
            return
        }
        if (loadedLanguage != requestedLanguage) app.runInBackground { cachedChapters(tracker, item.id, requestedLanguage) }?.let { cached ->
            show(cached.value, requestedLanguage)
            if (cached.isFresh) return fetchProgress()
        }
        // parity: sources.new-page
        val problem = failure { show(app.runInBackground { fetchChapters(tracker, item.id, requestedLanguage) }, requestedLanguage) }
        sourceWithoutSeries = app.runInBackground { logErrors { sourceWithoutSeries(tracker, item.id) } }
        // An older list is better than none.
        if (loadedLanguage != requestedLanguage) error = problem
        if (problem == null) fetchProgress()
    }
    // parity: sources.server-progress
    private suspend fun fetchProgress() {
        chapters?.let { all -> failure { if (app.runInBackground { fetchRemoteProgress(tracker, item.id, all) }) app.readElsewhere() } }
    }
    private suspend fun show(found: List<Chapter>, language: String) {
        val (next, gap) = app.runInBackground { expectedReleaseText(tracker, item.id, found) to logErrors { missingInSourcesCount(tracker, item.id) } }
        // The user may have picked another one since.
        if (language != this.language) return
        chapters = found
        expectedRelease = next
        missingInSources = gap
        loadedLanguage = language
        revision += 1
    }
    /** Another setting can change what chapters have, such as comments. */
    suspend fun reloadCached() { loadedLanguage?.let { language -> app.runInBackground { cachedChapters(tracker, item.id, language) }?.let { show(it.value, language) } } }
    val downloads by derivedStateOf { app.downloads.states(tracker, item.id) }
    /** In reading order, whichever way the list goes. */
    fun download(picked: List<Chapter>) = picked.mapTo(HashSet()) { it.id }.let { ids -> app.downloads.add(chapters.orEmpty().asReversed().filter { it.id in ids }, item, tracker) }
    fun removeDownload(chapter: Chapter) = app.downloads.remove(tracker, item.id, listOf(chapter.id))
    fun groupSettingsChanged() { revision += 1 }

    /** The one whose number is asked for. */
    var renumberedChapter by mutableStateOf<Chapter?>(null)
    /** Nothing for one that doesn't count as a chapter. */
    // parity: chapters.correct-number
    fun setNumber(chapter: Chapter, number: String?) {
        app.offerUndo(core.showErrors { setChapterNumber(tracker, item.id, chapter, number) })
        app.librariesChanged()
        app.scope.launch { reloadCached() }
    }
    // parity: chapters.ignore-gap
    fun ignoreGap(between: List<String>) {
        app.offerUndo(core.showErrors { ignoreGap(tracker, item.id, chapters.orEmpty(), between) })
        app.scope.launch { reloadCached() }
    }
    fun resetIgnoredGaps() {
        core.showErrors { resetIgnoredGaps(tracker, item.id) }
        app.scope.launch { reloadCached() }
    }

    fun bookmark(chapters: List<Chapter>, isOn: Boolean) {
        core.showErrors { setBookmarks(tracker, item, chapters.map { NamedChapter(it.id, it.name) }, isOn) }
        app.historyChanged()
    }
    /** On this device. Trackers keep one number, which "Mark as Read up to Here" sets. */
    fun markRead(chapters: List<Chapter>) {
        app.offerUndo(core.showErrors { markChaptersRead(tracker, item, chapters.map { NamedChapter(it.id, it.name) }) })
        app.readElsewhere()
    }
    fun markUnread(chapters: List<Chapter>) {
        app.offerUndo(core.showErrors { markChaptersUnread(tracker, item.id, chapters.map { it.id }) })
        app.readElsewhere()
    }

    fun showComments(site: CommentsProvider, chapter: Chapter) { openComments = chapterCommentsPage(site.id, item.id, chapter) }

    val titles get() = listOf(info.title) + info.altTitles
    var isFindingSource by mutableStateOf(false)
        private set
    /** Finds a source that certainly has the series, and opens the chapter with it unless the page was closed meanwhile. */
    // parity: series.find-source
    private fun findSource(chapter: Chapter, view: ChapterListContent, isPrivate: Boolean) {
        if (!AppSettings.options.linksSourcesAutomatically || isFindingSource) return
        isFindingSource = true
        app.scope.launch {
            failure {
                val undo = app.runInBackground { linkMatchingSource(tracker, item.id, titles) } ?: return@failure
                app.offerUndo(undo)
                sources.sourceFound()
                if (openedChapter == chapter) {
                    openedChapter = null
                    open(chapter, view, isPrivate)
                }
            }
            isFindingSource = false
        }
    }

    // parity: reader.prepares
    suspend fun preload(next: String?) {
        val chapter = chapters?.find { it.id == next } ?: return
        if (links.isEmpty()) return
        // A user who is only passing by doesn't stay for long.
        delay(1000)
        // It runs ahead of time, so a failure isn't shown.
        failure { PageLoader.preload(chapter.id, app.runInBackground { preloadChapter(tracker, item.id, chapter, links, Connection.isExpensive) }) }
    }

    /** Without a source, there are still the releases to look at. */
    fun open(chapter: Chapter, view: ChapterListContent, isPrivate: Boolean = false, fromFirstPage: Boolean = false) {
        if (links.isEmpty()) {
            openedChapter = chapter
            findSource(chapter, view, isPrivate)
            return
        }
        val readable = view.readableIds.toSet()
        val reader = ReaderModel(app, tracker, item, info.mature, info.reading, chapters.orEmpty().filter { it.id == chapter.id || it.id in readable }, links, chapter, isPrivate)
        if (fromFirstPage) reader.startPosition = ReadingPosition(0u, 0u, 0.0)
        app.read(reader)
    }
}
