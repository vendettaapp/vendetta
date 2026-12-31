package party.cleo.vendetta.reader

import android.content.res.Configuration
import android.os.SystemClock
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import java.time.LocalTime
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FavoritePage
import party.cleo.vendetta.core.Illustration as Drawing
import party.cleo.vendetta.core.ImageHash
import party.cleo.vendetta.core.InputAction
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.NamedChapter
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderNotice
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ReaderRotation
import party.cleo.vendetta.core.ReaderScope
import party.cleo.vendetta.core.ReaderState
import party.cleo.vendetta.core.ReadingDirection
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.ReadingSession
import party.cleo.vendetta.core.ReturnPosition
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SessionConditions
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.favoriteCropCenter
import party.cleo.vendetta.core.findFavoritePage
import party.cleo.vendetta.core.searchChapters
import party.cleo.vendetta.core.sharedPageName
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.ReaderSettings

/** The state of an open reader. It starts at a chapter from the tracker's list and continues with the ones around it. */
// parity: reader.continuous, reader.position, reader.progress, reader.source
class ReaderModel(
    val app: AppModel,
    val tracker: String,
    val item: SeriesItem,
    private val isMature: Boolean,
    val direction: ReadingDirection?,
    chapters: List<Chapter>,
    links: List<SourceLink>,
    chapter: Chapter,
    /** Private, no matter what the settings say. */
    private val isAlwaysPrivate: Boolean = false,
) {
    /** Newest first. */
    var chapters by mutableStateOf(chapters)
        private set
    /** In reading order. Each is the next one of the chapter before it. */
    var openChapters by mutableStateOf(listOf(ReaderChapter(chapter)))
    var current by mutableStateOf(openChapters.first())
    /** Counts from 0, without hidden pages. */
    var page by mutableIntStateOf(0)
    /** The page next to `page` if two are side by side, otherwise the same. */
    var lastPage by mutableIntStateOf(0)
    /** Whether the reader is between two chapters. */
    var isAtTransition by mutableStateOf(false)
    /** Changes when the viewer has to start again at another position. */
    var reloadToken by mutableIntStateOf(0)
    var showsControls by mutableStateOf(true)
    /** When scrolling or a page turn last hid the controls. */
    private var controlsHiddenAt = -10_000L
    // parity: reader.late-taps
    fun hideControls() {
        showsControls = false
        controlsHiddenAt = SystemClock.elapsedRealtime()
    }
    /** Whether a held finger magnifies the page. `magnifierPoint` is a part of the screen, from 0 to 1. */
    var isMagnifying by mutableStateOf(false)
    var magnifierPoint by mutableStateOf(Offset(0.5f, 0.5f))
    /** The chapter for which the user is picking the right chapter of a source. */
    var chapterToMatch by mutableStateOf<ReaderChapter?>(null)
    /** The page with an open menu. */
    var menuPage by mutableStateOf<ReaderPage?>(null)
    /** The selection of what to hide everywhere. */
    var eraseDraft by mutableStateOf<EraseDraft?>(null)
    var pageCrop by mutableStateOf<PageCrop?>(null)
    var comparison by mutableStateOf<SourceComparison?>(null)
    /** Only the first one is visible. The others wait. */
    var notices by mutableStateOf(emptyList<ReaderNotice>())
    /** The picture of the tap zones, in the user's first chapter. */
    var tapZonesTutorial by mutableStateOf<Drawing?>(null)
    /** What was hidden everywhere at the last lookup. */
    var hiddenHashes = emptyList<ImageHash>()
    /** Whether inpainting was possible at the last lookup. */
    var canInpaint = false
    /** The chapter with open comments. */
    var openComments by mutableStateOf<PageRef?>(null)
    /** The last chapter of the series, if the user can mark the series as completed after it. */
    var completionChapter by mutableStateOf<Chapter?>(null)
    var wantsClose by mutableStateOf(false)
    /** Whether the reader was opened from the series page. */
    var isFromSeries = true
    // parity: reader.series-page
    fun showSeries() { if (isFromSeries) wantsClose = true else app.show(item.id, tracker) }
    var isAutomatic by mutableStateOf(false)
    /** Whether automatic reading is on, but paused. */
    var isAutomaticPaused by mutableStateOf(false)
        private set
    val isRunning get() = isAutomatic && !isAutomaticPaused
    /** Whether nothing was touched for so long that the screen may turn off. */
    var isIdle by mutableStateOf(false)
    val keepsAwake get() = options.screenTimeout.seconds() != 0u && !isIdle
    /** When the user last touched or pressed something. */
    private var lastInteraction = SystemClock.elapsedRealtime()
    fun recordInteraction() {
        lastInteraction = SystemClock.elapsedRealtime()
        isIdle = false
    }
    // parity: reader.stays-on
    suspend fun waitForIdle() {
        val seconds = options.screenTimeout.seconds()?.toLong() ?: return
        while (keepsAwake) {
            if (isRunning) lastInteraction = SystemClock.elapsedRealtime()
            val left = seconds * 1000 + lastInteraction - SystemClock.elapsedRealtime()
            if (left <= 0) isIdle = true else delay(left)
        }
    }
    private var automaticStop: Job? = null
    /** The time counts from the start of automatic reading, or from when it continues. */
    // parity: reader.stop-after
    fun scheduleAutomaticStop() {
        automaticStop?.cancel()
        automaticStop = null
        isIdle = false
        val seconds = if (isRunning) options.autoStopDelay.seconds() else null
        if (seconds != null) automaticStop = readerScope.launch {
            delay(seconds.toLong() * 1000)
            isAutomatic = false
            isIdle = true
        }
    }
    /** Goes up when the user starts, pauses or adjusts automatic reading. */
    var automaticChangeCount by mutableIntStateOf(0)
        private set
    /** Pages that are shown alone although they would fit next to another. */
    var unpairedPages by mutableStateOf(emptySet<ReaderPage>())
    /** Whether any two pages are shown next to each other. */
    var hasPairs by mutableStateOf(false)
    /** The color of the paper at the edges of the current page. */
    var paperColor by mutableStateOf<Color?>(null)
    /** `paperColor` with the color filters applied. */
    val displayedPaperColor get() = if (options.invertsAll()) paperColor?.inverted else paperColor
    /** The sources of the series, in the order in which they are tried. */
    var links by mutableStateOf(links)
    /** The source that the series uses by default. */
    var preferredLink = links.firstOrNull()
    /** The source that the user picked in the reader. It is preferred over a download from another source. */
    var pickedLink: SourceLink? = null
    /** The same until a chapter is open, which shows whether it works. */
    var untestedLink: SourceLink? = null
    var bookmarks by mutableStateOf(emptySet<String>())
        private set
    private var favorites by mutableStateOf(emptyList<FavoritePage>())
    /** Whether the user made the last move. Opening a chapter and jumping to a page don't count. */
    var isReading by mutableStateOf(false)
    /** Whether pages are put back together from the images of this series. */
    var rebuildsPages = logErrors { app.core.rebuildsPages(tracker, item.id, direction) } ?: false
    /** Decides what counts as read, what to save and what to load. */
    val session = ReadingSession(
        chapters, logErrors { app.core.seriesHistory(tracker, item.id) }.orEmpty(), logErrors { app.core.chaptersMarkedUnread(tracker, item.id) }.orEmpty(),
        logErrors { app.core.filteredChapters(tracker, item.id, chapters) }.orEmpty(), direction,
        // Several pages in one image have the shape of a long strip.
        wasLongStrip = !rebuildsPages && logErrors { app.core.wasLongStrip(tracker, item.id) } == true,
    )
    /** The conditions that the session was told last. */
    var sessionConditions: SessionConditions? = null
    /** The mode that "Automatic" stands for in this series. */
    var defaultMode by mutableStateOf(session.defaultMode())
    /** The average reading time of a page in this series. */
    val secondsPerPage by lazy { logErrors { app.core.averageSecondsPerPage(tracker, item.id) } }
    /** The group of the chapter that was read before this one. */
    var lastGroup: String? = null
    /** Whether the current chapter already has progress. The session needs no more reports from within a page then. */
    var hasCountedProgress = false
    /** The position before a jump. */
    var returnPosition by mutableStateOf<ReturnPosition?>(null)
    /** Whether the thumbnails are open. */
    var isScrubbing by mutableStateOf(false)
    /** Whether nothing is saved and no tracker is updated. */
    val isPrivate by derivedStateOf {
        AppSettings.revision
        isAlwaysPrivate || logErrors { app.core.isReadingPrivate(tracker, item.id, isMature) } ?: AppSettings.options.isPrivate
    }

    /** The chapter on the website of its source, or on the tracker's if the source has none. */
    val chapterUrl get() = current.url

    val loader = PageLoader()
    /** Runs `work` until the reader is closed. */
    val readerScope = MainScope()
    var viewer: ReaderViewer? = null
    /** The point of the page in the middle of the screen, from 0 to 1. */
    var offset = 0.0
    /** Where to start, if not at the saved position of the chapter. */
    var startPosition: ReadingPosition? = null

    init {
        bookmarks = logErrors { app.core.bookmarks(tracker, item.id) }.orEmpty().mapTo(mutableSetOf()) { it.chapter }
        loadFavorites()
        loader.onSizeChanged = { page ->
            val heightRatio = page.heightRatio?.toDouble()
            if (heightRatio != null && session.recordPageSize(page.chapter, page.sourceIndex.toUInt(), (chapter(page.chapter)?.allPages?.size ?: 0).toUInt(), heightRatio)) {
                defaultMode = session.defaultMode()
                if (!isPrivate) logErrors { app.core.cacheLongStrip(tracker, item.id, defaultMode.isLongStrip()) }
                if (options.mode == ReaderMode.AUTOMATIC) session.modeNotice()?.let(::showNotice)
            }
            viewer?.pageSizeChanged(page)
        }
        loader.onErased = ::pageErased
        loader.onPartialMatch = ::shareNeighborMatch
        loader.onUrlsExpired = { id -> chapter(id)?.let { readerScope.launch { refreshPageUrls(it) } } }
        updateHiddenParts()
        load(current)
    }
    /** Replaces the cached chapter list with the current one. */
    fun updateChapters(chapters: List<Chapter>) {
        if (chapters.none { it.id == current.id }) return
        this.chapters = chapters
        session.updateChapters(chapters)
    }
    /** Runs work that the reader can do without, and logs its errors. */
    fun <T> logErrors(work: () -> T): T? = try { work() } catch (e: CoreException) {
        if (e !is CoreException.Cancelled) Logbook.add(LogLevel.WARNING, LogArea.READER, "Something didn't work: ${e.logText}")
        null
    }

    /** Settings that are changed in the reader only apply to this series. */
    val scope get() = ReaderScope.Series(tracker, item.id)
    /** The type of the series, which can have its own settings. Null if it is unknown. */
    val seriesKind by lazy { logErrors { app.core.seriesKind(tracker, item.id) } }
    /** Whether the device is in dark mode, and the hour. Some options only apply at night. */
    // parity: reader.at-night
    var darkModeAndHour by mutableStateOf((VendettaApp.context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES) to LocalTime.now().hour)
    private var cachedOptions: Triple<Pair<Int, Int>, Pair<Boolean, Int>, ReaderOptions>? = null
    /** The reader options, read again after every change of a setting. */
    val options: ReaderOptions
        get() {
            val changes = AppSettings.revision to ReaderSettings.revision
            val cached = cachedOptions
            val darkModeAndHour = darkModeAndHour
            if (cached?.first == changes && cached.second == darkModeAndHour) return cached.third
            // After an error the last options stay in use. The first time there are none.
            val options = if (cached == null) app.core.readerOptions(scope) else logErrors { app.core.readerOptions(scope) } ?: cached.third
            return options.effectiveAt(darkModeAndHour.first, darkModeAndHour.second.toUInt()).let { if (isEink) it.onEink(AppSettings.options.pageContrast) else it }.also { cachedOptions = Triple(changes, darkModeAndHour, it) }
        }
    val mode get() = options.mode.let { if (it == ReaderMode.AUTOMATIC) defaultMode else it }
    fun setMode(mode: ReaderMode) {
        logErrors { app.core.setReaderMode(scope, if (mode == defaultMode) ReaderMode.AUTOMATIC else mode) }
        AppSettings.reload()
    }
    fun setRotation(rotation: ReaderRotation) {
        logErrors { app.core.setReaderRotation(scope, rotation) }
        AppSettings.reload()
    }
    val isCropped get() = options.let { if (mode.isLongStrip()) it.cropsLongStrips else it.cropsPages }
    fun setCrop(isOn: Boolean) {
        logErrors { app.core.setReaderCrop(scope, mode, isOn) }
        AppSettings.reload()
    }
    private val pageProcessing by derivedStateOf { options.pageProcessing(mode) }
    /** [neighbor] is the page next to it on the screen. */
    fun renderOptions(region: PageRegion = PageRegion.WHOLE, neighbor: ReaderPage?) =
        RenderOptions(region, pageProcessing, options.sharpensImages, options.fullSize, neighbor?.takeIf { pageProcessing.matchesChapter }?.sourceIndex?.toUInt())
    fun neighbor(page: ReaderPage): ReaderPage? = viewer?.adjacentPages(page)?.takeIf { !it.isStacked }?.pages?.firstOrNull { it !== page }

    fun toggleBookmark(chapter: Chapter) {
        val isNew = chapter.id !in bookmarks
        app.core.showErrors {
            setBookmarks(tracker, item, listOf(NamedChapter(chapter.id, chapter.name)), isNew)
            bookmarks = if (isNew) bookmarks + chapter.id else bookmarks - chapter.id
        }
    }

    /** The series in the library, with its score. */
    // parity: reader.score
    val libraryEntry get() = if (app.tracker.id == tracker) app.library?.entry(item.id) else null
    val tracking get() = app.tracker.tracking
    fun updateTracking(tracking: Tracking) {
        libraryEntry?.let { app.library?.set(tracking, it.item) }
        updateHistory()
    }

    /** Whether the end of a chapter offers to add the series to the library. */
    // parity: reader.add-at-end
    val canBeAdded get() = libraryEntry == null && app.tracker.id == tracker && app.library != null && !isPrivate
    fun addToLibrary(chapter: Chapter) { app.library?.readUpTo(chapter, item) }
    /** The title of a chapter, unless the settings hide it as a spoiler. */
    // parity: reader.hidden-titles
    fun title(chapter: Chapter) = chapter.subtitle?.takeIf { AppSettings.options.chapterTitles.showsTitle(isRead(chapter)) }

    /** Searches by number or title. Hidden titles aren't searched. */
    fun chapters(text: String): List<Chapter> {
        if (text.isBlank()) return chapters
        val chaptersById = chapters.associateBy { it.id }
        return searchChapters(chapters.map { it.copy(subtitle = title(it)) }, text).mapNotNull(chaptersById::get)
    }
    /** The file name for a shared page. */
    fun fileName(page: ReaderPage) = sharedPageName(item.title, chapter(page.chapter)?.chapter?.name, page.sourceIndex.toUInt())

    /** The favorite page that the visible part of `page` belongs to. */
    fun favorite(page: ReaderPage) = findFavoritePage(favorites, page.chapter, page.sourceIndex.toUInt(), visibleCenter(page))
    /** Adds the visible part to the favorite pages, or removes it. */
    // parity: reader.favorite-pages
    suspend fun toggleFavorite(page: ReaderPage) {
        val favorite = favorite(page)
        val error = failure {
            if (favorite != null) {
                app.core.removeFavoritePages(listOf(favorite.id))
                showNotice(ReaderNotice.FavoriteRemoved)
            } else {
                val centerY = visibleCenter(page)
                val image = loader.favoriteImage(page, centerY)
                val chapter = chapter(page.chapter)
                val newFavorite = FavoritePage("", item, page.chapter, chapter?.chapter?.name.orEmpty(), page.sourceIndex.toUInt(), (chapter?.sourcePageCount ?: 0).toUInt(), favoriteCropCenter((page.heightRatio ?: 1f).toDouble(), centerY), null, 0)
                showNotice(ReaderNotice.FavoriteAdded(app.runInBackground { addFavoritePage(tracker, newFavorite, image) }))
            }
            loadFavorites()
        }
        if (error != null) app.startError = error
    }
    fun loadFavorites() { favorites = logErrors { app.core.favoritePages(tracker, item.id, "") }.orEmpty().flatMap { it.pages } }

    /** Retries what failed without a connection. */
    // parity: reader.retry-all
    fun connectionRestored() {
        loader.retryAll()
        openChapters.filter { (it.state as? ReaderChapter.State.Failed)?.error is CoreException.Network }.forEach(::retry)
    }

    // parity: reader.cover
    suspend fun useAsCover(page: ReaderPage) {
        val image = loader.cover(page, visibleCenter(page))
        showNotice(app.runInBackground { usePageAsCover(tracker, item.id, image) })
        app.coversChanged()
    }

    fun switchAutomatic(isOn: Boolean) {
        isAutomatic = isOn
        // Shows the buttons for a moment, so that the user finds them.
        pauseAutomatic(false)
        if (isOn) continueReading()
    }
    fun pauseAutomatic(isPaused: Boolean) {
        isAutomaticPaused = isPaused
        automaticChangeCount += 1
        scheduleAutomaticStop()
    }
    // parity: reader.auto-speed
    fun changeSpeed(raisesNumber: Boolean) {
        automaticChangeCount += 1
        logErrors { app.core.changeSpeed(mode, raisesNumber) }
        AppSettings.reload()
    }
    fun reloadPage(page: ReaderPage) {
        loader.reload(page)
        viewer?.pageSizeChanged(page)
        loadAround(listOf(page))
    }

    fun close() {
        Logbook.add(LogLevel.NORMAL, LogArea.READER, "The reader is closed on page ${page + 1} of ${current.pages.size}")
        saveProgress()
        openChapters.forEach { it.cancelTasks() }
        readerScope.cancel()
        isAutomatic = false
        scheduleAutomaticStop()
        loader.close(openChapters.flatMap { it.loadedPages })
        val limit = AppSettings.options.pageCacheLimitBytes.toLong()
        app.scope.launch {
            // Waits for the last write.
            launch(writeDispatcher) {}.join()
            app.readElsewhere()
            app.downloads.cleanUpAfterReading(tracker, item.id)
            app.downloads.queueAutoDownloads(tracker)
            PageFiles.trim(limit)
        }
    }

    /** Whether a view covers the pages. */
    val hasOverlay get() = tapZonesTutorial != null || eraseDraft != null || pageCrop != null || comparison != null
    fun closeOverlay() {
        tapZonesTutorial = null
        eraseDraft = null
        pageCrop = null
        comparison = null
    }
    val state get() = ReaderState(mode, showsControls, isAutomatic, viewer?.isZoomed == true, secondsSinceControlsHid = (SystemClock.elapsedRealtime() - controlsHiddenAt) / 1000.0)
    /** Runs an action. Those that need a point on a page are handled by the gestures. */
    fun perform(action: InputAction) {
        recordInteraction()
        when (action) {
            InputAction.TOGGLE_CONTROLS -> showsControls = !showsControls
            InputAction.FORWARD -> turn(1)
            InputAction.BACK -> turn(-1)
            InputAction.NEXT_CHAPTER -> next(current.chapter)?.let(::open)
            InputAction.PREVIOUS_CHAPTER -> previous(current.chapter)?.let(::open)
            InputAction.TOGGLE_AUTOMATIC_READING -> if (isAutomatic) pauseAutomatic(!isAutomaticPaused) else switchAutomatic(true)
            InputAction.CLOSE -> wantsClose = true
            InputAction.MENU, InputAction.TOGGLE_FAVORITE_PAGE, InputAction.ZOOM, InputAction.MAGNIFY, InputAction.NOTHING -> {}
        }
    }
    fun turn(step: Int) {
        continueReading()
        viewer?.turn(step)
    }
}
