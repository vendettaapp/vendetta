package party.cleo.vendetta.reader

import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.core.Bookmark
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.LeafPart
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.ReaderBackdrop
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ReaderRotation
import party.cleo.vendetta.core.Reading
import party.cleo.vendetta.core.ReadingDirection
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.usualMode
import party.cleo.vendetta.settings.AppSettings

/** Where to go in a chapter, as it is remembered. */
class ReadingPlace(val page: Int, val pages: Int, val offset: Double)

/** Where reading was before a jump. */
data class ReaderOrigin(val chapter: Chapter, val page: Int, /** The same as it is remembered. */ val place: Int, val total: Int, val offset: Double)

/** One sitting: it starts at a chapter from the tracker's list and goes on to the ones around it. */
// parity: reader.continuous, reader.position, reader.progress, reader.source
class ReaderModel(
    val app: AppModel,
    val tracker: String,
    val item: SeriesItem,
    private val isMature: Boolean,
    private val direction: ReadingDirection?,
    /** Newest first. */
    val chapters: List<Chapter>,
    links: List<SourceLink>,
    chapter: Chapter,
    /** Whatever the settings say. */
    private val asksPrivacy: Boolean = false,
) {
    /** In reading order, without holes. */
    var opened by mutableStateOf(listOf(ReaderChapter(chapter)))
    var current by mutableStateOf(opened.first())
    /** From 0. */
    var page by mutableIntStateOf(0)
    /** Between two chapters. */
    var isAtTurn by mutableStateOf(false)
    /** Changes when the pages start over at another place. */
    var visit by mutableIntStateOf(0)
    var showsControls by mutableStateOf(true)
    /** The chapter whose counterpart is being picked. */
    var choosing by mutableStateOf<ReaderChapter?>(null)
    /** The page whose menu is open. */
    var menu by mutableStateOf<ReaderPage?>(null)
    /** The comments that are open. */
    var commented by mutableStateOf<PageRef?>(null)
    var wantsClose by mutableStateOf(false)
    var isAutomatic by mutableStateOf(false)
    /** Moving by itself, but not right now. */
    var isHeld by mutableStateOf(false)
        private set
    val isRunning get() = isAutomatic && !isHeld
    /** It stopped because its time was over, so the screen may go dark. */
    var isAsleep by mutableStateOf(false)
    private var stopping: Job? = null
    /** Counts from when it starts or goes on. */
    // parity: reader.stop-after
    fun stopLater() {
        stopping?.cancel()
        stopping = null
        isAsleep = false
        val seconds = if (isRunning) options.stopAfter.seconds() else null
        if (seconds != null) stopping = app.scope.launch {
            delay(seconds.toLong() * 1000)
            isAutomatic = false
            isAsleep = true
        }
    }
    /** Goes up when the reader did something about it. */
    var touches by mutableIntStateOf(0)
        private set
    /** Pages that stand alone although they would fit next to another. */
    var alone by mutableStateOf(emptySet<ReaderPage>())
    /** Two pages are next to each other somewhere. */
    var hasPairs by mutableStateOf(false)
    /** What the current page has around its edge. */
    var paper by mutableStateOf<Color?>(null)
    /** Tried in this order. */
    var links by mutableStateOf(links)
    /** From the menu, so downloads from elsewhere aren't wanted. */
    var chosen: SourceLink? = null
    /** The chapter whose followers were asked for. */
    var ahead: String? = null
    var history by mutableStateOf(emptyMap<String, Reading>())
    /** Marked so, whatever the tracker's number says. */
    var unread = emptySet<String>()
    var bookmarks by mutableStateOf(emptySet<String>())
        private set
    /** Tall pages say strip when the tracker doesn't know. */
    private var tallest by mutableStateOf<Double?>(null)
    /** Whether the last move was made by hand. Opening a chapter and jumping to a page isn't reading. */
    var isReading by mutableStateOf(false)
    /** Chapters that were read in and not just opened. Only these are saved. */
    val begun = mutableSetOf<String>()
    var origin by mutableStateOf<ReaderOrigin?>(null)
    /** The strip of pages is open. */
    var isScrubbing by mutableStateOf(false)
    /** Saves nothing and tells no tracker. */
    val isPrivate by derivedStateOf {
        AppSettings.changes
        asksPrivacy || quietly { app.core.readsPrivately(tracker, item.id, isMature) } ?: AppSettings.options.isPrivate
    }

    /** The chapter on the website of the source it is read from, or on the tracker's when the source has none. */
    val address get() = current.address

    val store = PageStore()
    var pager: ReaderPager? = null
    /** How far down the page the middle of the screen is. */
    var offset = 0.0
    var since = System.currentTimeMillis()
    /** Where to start instead of where the chapter was left. */
    var place: ReadingPlace? = null

    init {
        history = quietly { app.core.seriesHistory(tracker, item.id) }.orEmpty().associateBy { it.chapter }
        unread = quietly { app.core.markedUnread(tracker, item.id) }.orEmpty().toSet()
        bookmarks = quietly { app.core.bookmarks(tracker, item.id) }.orEmpty().mapTo(mutableSetOf()) { it.chapter }
        store.measured = { page ->
            val shape = page.shape?.toDouble()
            if (direction == null && shape != null && shape > (tallest ?: 0.0)) tallest = shape
            pager?.measured(page)
        }
        store.hidden = quietly { app.core.hiddenPages() }.orEmpty().map { it.look }
        store.foundHidden = ::drop
        load(current)
    }
    /** Reading goes on without these. */
    fun <T> quietly(work: () -> T): T? = try { work() } catch (e: CoreException) {
        Logbook.add("reader: ${e.detail}")
        null
    }

    var known: Pair<Int, ReaderOptions>? = null
    /** The core can't say when they change, so they are asked for after every change of a setting. */
    val options: ReaderOptions
        get() {
            val changes = AppSettings.changes
            val last = known
            if (last?.first == changes) return last.second
            // Reading goes on with those it had. Without any there would be nothing to go by.
            val options = if (last == null) app.core.readerOptions(item.id) else quietly { app.core.readerOptions(item.id) } ?: last.second
            known = changes to options
            return options
        }
    val mode get() = options.mode.let { if (it == ReaderMode.AUTOMATIC) usual else it }
    /** What "Automatic" comes down to. */
    val usual by derivedStateOf { usualMode(direction, tallest) }
    fun change(mode: ReaderMode) {
        quietly { app.core.setReaderMode(item.id, if (mode == usual) ReaderMode.AUTOMATIC else mode) }
        AppSettings.reload()
    }
    /** For this series. */
    fun rotate(rotation: ReaderRotation) {
        quietly { app.core.setReaderRotation(item.id, rotation) }
        AppSettings.reload()
    }
    val isCropped get() = options.let { if (mode.isStrip()) it.cropsStrips else it.cropsPages }
    fun crop(isOn: Boolean) {
        quietly { app.core.setReaderCrop(item.id, mode, isOn) }
        AppSettings.reload()
    }
    fun treatment(part: LeafPart = LeafPart.WHOLE) =
        options.let { Treatment(part, isCropped, it.sharpens, it.fullSize, cuts = mode.isStrip() && it.cutsGaps, findsPaper = it.backdrop == ReaderBackdrop.PAGE) }

    fun bookmark(chapter: Chapter) {
        val isNew = chapter.id !in bookmarks
        app.core.attempt {
            if (isNew) addBookmark(tracker, Bookmark(item, chapter.id, chapter.name, 0)) else removeBookmark(tracker, item.id, chapter.id)
            bookmarks = if (isNew) bookmarks + chapter.id else bookmarks - chapter.id
        }
    }

    /** In the library, which is where a score goes. */
    // parity: reader.score
    val entry get() = if (app.tracker.id == tracker) app.library?.entry(item.id) else null
    val tracking get() = app.tracker.tracking
    fun change(tracking: Tracking) { entry?.let { app.library?.set(listOf(it.item to tracking), quietly = true) } }

    /** What stopped one page usually stopped its neighbours, so they all try again together. */
    // parity: reader.retry-all
    val retries = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    fun loadFailedPages() { retries.tryEmit(Unit) }

    // parity: reader.cover
    suspend fun useAsCover(page: ReaderPage) {
        val picture = store.cover(page, middle(page))
        app.ask { setOwnPicture(tracker, item.id, picture) }
        app.coversChanged()
    }

    fun automate(isOn: Boolean) {
        isAutomatic = isOn
        // Its buttons are there for a moment, to find them.
        hold(false)
        if (isOn) goesOn()
    }
    fun hold(isOn: Boolean) {
        isHeld = isOn
        touches += 1
        stopLater()
    }
    // parity: reader.auto-speed
    fun changeSpeed(step: Int) {
        touches += 1
        val (id, value) = if (mode.isStrip()) "scrollSpeed" to (options.scrollSpeed + step * 10).coerceIn(20.0, 400.0) else "pageSeconds" to (options.pageSeconds - step).coerceIn(2.0, 60.0)
        quietly { app.core.changeReader(item.id, id, FormValue.Number(value)) }
        AppSettings.reload()
    }
    /** The page in front leaves its neighbour, so all after it change partners. */
    // parity: reader.shift-pairs
    fun shiftPairs() {
        val page = current.pages.getOrNull(page) ?: return
        alone = if (page in alone) alone - page else alone + page
    }
    fun loadAgain(page: ReaderPage) {
        store.forget(page)
        pager?.measured(page)
        look(listOf(page))
    }

    fun close() {
        remember()
        opened.forEach { it.work?.cancel() }
        isAutomatic = false
        stopLater()
        store.close()
        val limit = AppSettings.options.pageLimit.toLong()
        app.scope.launch {
            // Behind the last write.
            launch(writer) {}.join()
            app.historyChanged()
            app.downloads.tidy(tracker, item.id)
            app.downloads.keepReady(tracker)
            PageFiles.trim(limit)
        }
    }

    /** Forward, back, or 0 for the controls. `x` and `y` go from 0 to 1. */
    fun step(x: Double, y: Double): Int {
        val mode = mode
        return options.step(mode, x, y)
    }
    fun tap(x: Double, y: Double) {
        val step = step(x, y)
        if (isScrubbing) isScrubbing = false else if (isAutomatic) hold(!isHeld) else if (showsControls || step == 0) showsControls = !showsControls else turn(step)
    }
    fun turn(step: Int) {
        goesOn()
        pager?.turn(step)
    }
}
