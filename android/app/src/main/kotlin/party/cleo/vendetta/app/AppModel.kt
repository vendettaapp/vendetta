package party.cleo.vendetta.app

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.core.content.edit
import java.io.File
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.core.AppRelease
import party.cleo.vendetta.core.AvailableTracker
import party.cleo.vendetta.core.BackupPart
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.Config
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.DeepLink
import party.cleo.vendetta.core.Extension
import party.cleo.vendetta.core.FavoritePage
import party.cleo.vendetta.core.HistoryFilter
import party.cleo.vendetta.core.ImportFile
import party.cleo.vendetta.core.ImportPick
import party.cleo.vendetta.core.ImportReport
import party.cleo.vendetta.core.InterruptedChapter
import party.cleo.vendetta.core.ReadingContinuation
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.RecentChange
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.ServerInput
import party.cleo.vendetta.core.SettingChangeEffect
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceServer
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Undo
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.isComicFile
import party.cleo.vendetta.core.isFromTracker
import party.cleo.vendetta.core.setDateWriter
import party.cleo.vendetta.design.setLibraryCoverUrls
import party.cleo.vendetta.downloads.DownloadManager
import party.cleo.vendetta.library.LibraryModel
import party.cleo.vendetta.reader.ReaderModel
import party.cleo.vendetta.reader.ReaderScreen
import party.cleo.vendetta.reader.writeDispatcher
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.BackupScreen
import party.cleo.vendetta.settings.LogServerScreen
import party.cleo.vendetta.sources.ExtensionHost
import party.cleo.vendetta.sources.LocalFilesModel
import party.cleo.vendetta.sources.LocalFilesScreen
import party.cleo.vendetta.sources.firstBytes
import party.cleo.vendetta.widgets.Widgets

/** App-wide state. Everything durable lives in the Rust core. */
class AppModel private constructor(context: Context, val core: Vendetta) {
    private val preferences = context.getSharedPreferences("app", Context.MODE_PRIVATE)
    /** For work that goes on when its screen is closed. */
    val scope = MainScope()

    val downloads = DownloadManager(this)
    var trackers by mutableStateOf(emptyList<Tracker>())
        private set
    private var libraries = emptyMap<String, LibraryModel>()
    private var currentId by mutableStateOf(preferences.getString(Demo.key("tracker"), null))
    /** Goes up when a setting changes what trackers return, so that screens load again. */
    var contentRevision by mutableIntStateOf(0)
        private set
    /** Goes up when something was read, so that screens show it. */
    var historyRevision by mutableIntStateOf(0)
        private set
    /** Goes up when a series got another cover. */
    var coverRevision by mutableIntStateOf(0)
        private set
    /** Extensions that have a newer version. */
    var extensionUpdates by mutableIntStateOf(0)
        private set
    /** Where comments come from, if anywhere. */
    var comments by mutableStateOf(emptyList<CommentsProvider>())
        private set
    /** The comment providers that show on chapters. */
    val chapterComments get() = comments.filter { it.showsOnChapters == true }
    /** The connected media servers. */
    var servers by mutableStateOf(emptyList<SourceServer>())
        private set
    /** Comics that the user has as files. */
    val files = LocalFilesModel(this)
    /** Where extensions run unless the user set up something else. */
    val defaultBackend = core.defaultSourceBackend()
    /** Some versions of the app only read from elsewhere. */
    val canRunExtensions get() = defaultBackend == SourceBackend.DEVICE

    /** What was opened on top of the tabs. */
    var sheet by mutableStateOf<AppSheet?>(null)
    fun closeSheet() {
        sheet = null
        // The built-in tracker shows what the settings hide or show.
        if (tracker.isBuiltIn) hidingChanged()
    }

    /** A newer version of the app, while it is offered. */
    var availableUpdate by mutableStateOf<AppRelease?>(null)
    var showsDiscordPrompt by mutableStateOf(false)
    suspend fun showStartupPrompts() {
        if (core.logErrors { isFirstStart() } == true) {
            showsDiscordPrompt = true
            return
        }
        val found = runInBackground { checkForUpdateAtStart() } ?: return
        if (sheet == null && fullScreen == null && !isStarting) availableUpdate = found
    }

    /** What fills the window, tabs too: the reader and the covers. */
    var fullScreen by mutableStateOf<(@Composable () -> Unit)?>(null)

    /** The current tracker. There always is one, because the built-in tracker can't be removed. */
    val tracker get() = trackers.firstOrNull { it.id == currentId } ?: trackers.first()

    /** The library of the current tracker, if it has one. */
    val library get() = library(tracker)
    fun library(of: Tracker) = libraries[of.id]

    init {
        AppSettings.setCore(core)
        show(core.trackers())
        reloadServers()
        cacheLibraryCovers()
    }
    private fun cacheLibraryCovers() { scope.launch { failure { setLibraryCoverUrls(runInBackground { libraryCoverUrls() }) } } }

    /** Runs core work off the main thread. */
    suspend fun <T> runInBackground(work: suspend Vendetta.() -> T): T = withContext(Dispatchers.Default) { core.work() }

    fun historyChanged() {
        historyRevision += 1
        // A server may have to learn about it.
        downloads.run("what was read has changed")
    }
    /** For chapters that were read or marked without a change of the library itself, also with a notification. */
    fun readElsewhere() {
        // Dates and chapters of volumes are counted by what was read here. Other libraries can have the same series.
        libraries.values.forEach { it.reload() }
        historyChanged()
    }
    fun coversChanged() {
        coverRevision += 1
        libraries.values.forEach { it.reload() }
        historyChanged()
    }
    /** The series whose menu opened the category sheet or the question before removing it. */
    var itemToCategorize by mutableStateOf<SeriesItem?>(null)
    var itemToRemove by mutableStateOf<SeriesItem?>(null)

    /** The last change, while it can still be undone. */
    var pendingUndo by mutableStateOf<Undo?>(null)
        private set
    fun offerUndo(step: Undo?) {
        if (step == null) return
        commitDownloadRemovals()
        pendingUndo = step
    }
    /** Hides the offer to undo after its time is over. */
    fun dismissUndo() {
        pendingUndo = null
        commitDownloadRemovals()
    }
    /** The open sheets that are windows of their own, the topmost last. That one offers to undo, as it covers what is behind it. */
    val openSheets = mutableStateListOf<Any>()
    /** Goes up with every undo, so that an open reader notices one from a sheet over it. */
    var undoCount by mutableIntStateOf(0)
        private set
    /** Files don't come back, so they stay until the series they belong to can't either. */
    // parity: library.remove-downloads
    private var downloadRemovals = emptyList<Pair<String, String>>()
    fun removeDownloads(tracker: String, series: List<String>, remove: () -> Unit) {
        val before = pendingUndo
        remove()
        // They stay with a series that couldn't be removed.
        if (pendingUndo !== before) downloadRemovals = series.map { tracker to it }
    }
    private fun commitDownloadRemovals() {
        downloadRemovals.forEach { (tracker, series) -> downloads.remove(tracker, series) }
        downloadRemovals = emptyList()
    }
    fun undoLastChange() {
        val step = pendingUndo ?: return
        pendingUndo = null
        downloadRemovals = emptyList()
        if (core.showErrors { undo(step) } != null) reloadAfterUndo()
    }
    suspend fun undo(change: RecentChange) {
        failure {
            runInBackground { undoChange(change.id) }
            reloadAfterUndo()
        }?.tell()
    }
    private fun reloadAfterUndo() {
        undoCount += 1
        librariesChanged()
        historyChanged()
        linksChanged()
        AppSettings.reload()
        if (!wasHidingChanged) return
        hidden = emptySet()
        wasHidingChanged = false
        hidingChanged()
    }

    /** Lists of series have to load again, because others are hidden now. */
    fun hidingChanged() { contentRevision += 1 }
    /** Goes up when the user changed what is on a page. */
    var pageRevision by mutableIntStateOf(0)
        private set
    fun pageChanged() { pageRevision += 1 }

    /** The series that were just hidden. The core leaves them out when the lists load again. */
    private var hidden by mutableStateOf(emptySet<String>())
    /** Whether a series was hidden or shown again since the lists were loaded again after an undo. */
    private var wasHidingChanged = false
    fun withoutHidden(items: List<SeriesItem>) = if (hidden.isEmpty()) items else items.filter { it.id !in hidden }
    fun hide(item: SeriesItem) {
        offerUndo(core.showErrors { setSeriesIgnored(tracker.id, item, true) } ?: return)
        hidden += item.id
        wasHidingChanged = true
        AppSettings.reload()
    }
    /** Leaves it out of the row Continue Reading until it is read again. */
    fun setAside(item: SeriesItem) {
        offerUndo(core.showErrors { setSeriesAside(tracker.id, item.id) })
        historyChanged()
    }
    fun unhide(item: SeriesItem) {
        offerUndo(core.showErrors { setSeriesIgnored(tracker.id, item, false) } ?: return)
        hidden -= item.id
        wasHidingChanged = true
        AppSettings.reload()
        hidingChanged()
    }
    /** For changes of the core to more than one library. */
    fun librariesChanged(linksNew: Boolean = true) = libraries.values.forEach { it.entriesChanged(linksNew) }

    /** A series that something outside of the app asked for. The library opens it. */
    var requestedSeries by mutableStateOf<String?>(null)
    fun show(series: String, tracker: String) {
        externalRequestCount += 1
        val listed = core.listedSeriesId(this.tracker.id, tracker, series)
        if (listed == null) select(trackers.firstOrNull { it.id == tracker } ?: return)
        fullScreen = null
        sheet = null
        requestedSeries = listed ?: series
    }

    /** Shows a series that belongs to a source, which only the built-in tracker has. */
    fun showSourceSeries(series: String) { trackers.firstOrNull { it.isBuiltIn }?.let { show(series, it.id) } }

    /** A tab that was asked for from outside of the app. */
    var requestedTab by mutableStateOf<TabContent?>(null)
    /** What to look for there. */
    var requestedQuery by mutableStateOf<String?>(null)
    /** For links, text that was shared, widgets and what holding the app's icon offers. */
    // parity: app.from-outside
    fun open(text: String) = afterUnlock { handleLink(text) }
    private fun afterUnlock(work: () -> Unit) {
        // Counts at once, so that nothing comes back that was open before.
        externalRequestCount += 1
        scope.launch {
            AppLock.waitUntilUnlocked()
            work()
        }
    }
    private fun handleLink(text: String) {
        val link = try { core.resolveLink(text, tracker.id) } catch (e: CoreException) { return e.tell() }
        fullScreen = null
        sheet = null
        when (link) {
            is DeepLink.Series -> show(link.series, link.tracker)
            is DeepLink.ContinueReading -> {
                select(trackers.firstOrNull { it.id == link.tracker } ?: return)
                read(link.item)
            }
            is DeepLink.ContinueLastRead -> read(core.logErrors { history(tracker.id, "", HistoryFilter.ALL, 0u, 1u) }?.firstOrNull()?.item ?: return)
            is DeepLink.Library -> requestedTab = TabContent.Library
            is DeepLink.LogServer -> sheet = AppSheet.Own { LogServerScreen(link.address) }
            is DeepLink.Search -> {
                requestedTab = TabContent.Search
                requestedQuery = link.query.ifEmpty { null }
            }
        }
    }
    /** A file that was opened with the app. The backup screen reads it. */
    var fileToOpen by mutableStateOf<Uri?>(null)
    /** Adds comics to the local files. Everything else may be a backup, so the backup screen gets it. */
    // parity: sources.files-open
    fun open(files: List<Uri>) = afterUnlock {
        scope.launch {
            val areComics = files.size > 1 || withContext(Dispatchers.IO) { runCatching { isComicFile(firstBytes(files[0])) }.getOrDefault(false) }
            fullScreen = null
            if (areComics) {
                sheet = AppSheet.Own { LocalFilesScreen() }
                this@AppModel.files.add(files)
            } else {
                fileToOpen = files[0]
                sheet = AppSheet.Own { BackupScreen(null) }
            }
        }
    }
    /** Opens the reader, or the page of the series if there is nothing left to read. */
    fun read(item: SeriesItem) {
        val tracker = tracker.id
        scope.launch {
            if (continueReading(item)) return@launch
            // It would lie over that page.
            fullScreen = null
            openSeriesPage(tracker, item)
        }
    }
    /** Does nothing if the user has switched to another tracker, which doesn't know the series. */
    private fun openSeriesPage(tracker: String, item: SeriesItem) { if (this.tracker.id == tracker) requestedSeries = item.id }

    /** Whether a series is about to be read. */
    var isStarting by mutableStateOf(false)
        private set
    var startError by mutableStateOf<CoreException?>(null)
    /** Goes up when a series got other sources. */
    var linkRevision by mutableIntStateOf(0)
        private set
    private val seriesIdsWithSources by derivedStateOf {
        linkRevision
        core.logErrors { seriesWithSources(tracker.id) }.orEmpty().toSet()
    }

    fun linksChanged() {
        linkRevision += 1
        // What waited for a source may have one now.
        downloads.run("a source was linked or changed")
    }
    /** What a source lists can be read there. */
    fun isLinked(series: String) = tracker.isBuiltIn && !isFromTracker(series) || series in seriesIdsWithSources

    fun read(reader: ReaderModel) {
        val screen = @Composable { ReaderScreen(reader) { fullScreen = null } }
        activeReader = reader to screen
        fullScreen = screen
    }
    private var activeReader: Pair<ReaderModel, @Composable () -> Unit>? = null
    /** The open reader. It stays open when Android takes only the screen away. */
    val reader get() = activeReader?.takeIf { it.second === fullScreen }?.first

    /** Returns whether there was something left to read. */
    suspend fun continueReading(item: SeriesItem): Boolean {
        if (isStarting) return true
        var next: ReadingContinuation? = null
        // Another one may be on screen by the time that it is found.
        val tracker = tracker.id
        startError = failure { next = findContinuation(tracker, item, null) }
        next?.let { read(tracker, item, it) }
        return next != null || startError != null
    }
    /** Opens the chapter of a favorite page at that page. */
    suspend fun open(page: FavoritePage) {
        if (isStarting) return
        val tracker = tracker.id
        startError = failure {
            // Its series says why it can't be read.
            val next = findContinuation(tracker, page.item, page.chapter)
            if (next == null || next.chapter.id != page.chapter) openSeriesPage(tracker, page.item)
            else read(tracker, page.item, next, ReadingPosition(page.page, page.pageCount, page.centerY ?: 0.0))
        }
    }
    /** Whether something could open now without taking away what the user is doing. */
    val isIdle get() = fullScreen == null && sheet == null && !isStarting
    private suspend fun findContinuation(tracker: String, item: SeriesItem, chapter: String?): ReadingContinuation? {
        isStarting = true
        return try { runInBackground { continueReading(tracker, item.id, chapter, isQuick = true) } } finally { isStarting = false }
    }
    private fun read(tracker: String, item: SeriesItem, at: ReadingContinuation, place: ReadingPosition? = null) {
        val reader = ReaderModel(this, tracker, item, at.info.mature, at.info.reading, at.chapters, at.links, at.chapter)
        reader.startPosition = place
        reader.isFromSeries = false
        read(reader)
        if (at.isStale) reader.readerScope.launch { failure { runInBackground { continueReading(tracker, item.id, null, isQuick = false) }?.let { reader.updateChapters(it.chapters) } } }
    }

    /** How often something outside of the app asked for a place in it. */
    var externalRequestCount = 0
        private set
    /** Android may close the app before the user comes back to it. */
    // parity: reader.comes-back
    fun saveOpenChapter() {
        // What was open is still waiting behind the lock.
        if (isRestoringChapter) return
        val open = reader?.takeIf { !it.isPrivate }?.let { InterruptedChapter(it.tracker, it.item, it.current.chapter.id) }
        scope.launch {
            // Behind the page it is at.
            withContext(writeDispatcher) { core.logErrors { saveOpenChapter(open) } }
            // The user may go on reading on another device.
            if (open != null) downloads.run("the app was left while reading")
            // Widgets may still get covers, and Android doesn't have to wait for that.
            updateShortcuts(this@AppModel)
            Widgets.update(this@AppModel)
            cacheLibraryCovers()
        }
    }
    private var isRestoringChapter = false
    /** Back to the chapter that was open, unless something else was asked for since. */
    suspend fun restoreOpenChapter(requestCount: Int) {
        isRestoringChapter = true
        try { AppLock.waitUntilUnlocked() } finally { isRestoringChapter = false }
        val open = core.logErrors { takeOpenChapter() } ?: return
        if (requestCount != this.externalRequestCount || fullScreen != null || isStarting) return
        select(trackers.firstOrNull { it.id == open.tracker } ?: return)
        // The page of the series says why it can't be read right now.
        val next = try { findContinuation(open.tracker, open.item, open.chapter) } catch (e: CoreException) { null }
        if (requestCount == this.externalRequestCount && fullScreen == null) if (next != null) read(open.tracker, open.item, next) else openSeriesPage(open.tracker, open.item)
    }

    fun reload() { core.showErrors { trackers() }?.let(::show) }
    private fun show(all: List<Tracker>) {
        libraries = all.filter { it.tracking != null }.associate { it.id to (libraries[it.id] ?: LibraryModel(it.id, this)) }
        trackers = all
        reloadComments()
    }
    private fun reloadComments() { comments = core.logErrors { commentsProviders() }.orEmpty() }

    fun select(tracker: Tracker) {
        currentId = tracker.id
        preferences.edit { putString(Demo.key("tracker"), tracker.id) }
        // Changes on one tracker can reach the others.
        libraries[tracker.id]?.reload()
    }

    suspend fun signIn(tracker: Tracker) {
        runInBackground { login(tracker.id) }
        signedIn(tracker)
    }
    /** For trackers that ask for a password or a token here. */
    suspend fun signIn(tracker: Tracker, name: String, secret: String) {
        runInBackground { loginWithCredentials(tracker.id, name, secret) }
        signedIn(tracker)
    }
    private suspend fun signedIn(tracker: Tracker) {
        reload()
        libraries[tracker.id]?.refresh(force = true)
    }

    suspend fun signOut(tracker: Tracker) {
        runInBackground { logout(tracker.id) }
        reload()
        libraries[tracker.id]?.reload()
    }

    /** Marks a tracker as signed out. Returns whether an account was signed in until now. */
    fun handleExpiredLogin(id: String): Boolean {
        val wasSignedIn = trackers.any { it.id == id && it.account != null }
        reload()
        return wasSignedIn
    }

    suspend fun install(available: AvailableTracker) {
        val tracker = runInBackground { installTracker(available.id, available.repository) }
        reload()
        select(tracker)
        sheet = null
    }

    /** Series and chapters then have other comments, or none. */
    suspend fun updateCommentSettings(change: suspend Vendetta.() -> Unit) {
        runInBackground(change)
        reloadComments()
        contentRevision += 1
    }

    /** Asks repositories for new tracker versions, at most once a day unless forced. */
    // parity: trackers.updates
    suspend fun updateTrackers(force: Boolean) {
        if (runInBackground { updateTrackers(force) }.isEmpty()) return
        reload()
        contentRevision += 1
    }

    // parity: sources.updates
    suspend fun checkExtensions() { extensionUpdates = runInBackground { checkSourceUpdates() }.toInt() }
    fun handleExtensionUpdates(extensions: List<Extension>, place: SourceBackend) {
        if (place == defaultBackend) extensionUpdates = extensions.count { it.isInstalled && it.hasUpdate }
    }

    /** Connects a media server. With `id`, the server with that id is changed instead. */
    suspend fun connect(entry: ServerInput, id: String?) {
        runInBackground { connectServer(entry, id) }
        reloadServers()
        downloads.run("a server was connected")
    }
    suspend fun disconnect(id: String) {
        runInBackground { disconnectServer(id) }
        reloadServers()
    }
    private fun reloadServers() { servers = core.logErrors { servers() }.orEmpty() }

    suspend fun remove(id: String) {
        runInBackground { removeTracker(id) }
        reload()
    }

    /** Restores a backup and reloads everything, because all of it may have changed. Without `parts`, all of them are restored. */
    suspend fun restore(backup: ByteArray, parts: List<BackupPart>? = null): List<String> {
        val failed = runInBackground { restoreBackup(backup, parts) }
        AppSettings.reload()
        reloadEverything()
        linksChanged()
        return failed
    }
    /** Reloads everything that shows titles or texts of the core. */
    private fun reloadEverything() {
        language = Texts.language
        reload()
        libraries.values.forEach { it.reload() }
        downloads.refresh()
        contentRevision += 1
        historyChanged()
    }

    suspend fun finishImport(file: ImportFile, picks: List<ImportPick>, tracker: String): ImportReport {
        val report = runInBackground { finishImport(tracker, file, picks) }
        libraries[tracker]?.entriesChanged()
        historyChanged()
        linksChanged()
        return report
    }

    private var language = Texts.language
    /** Some names, and lines on pages, come from the core with their texts. */
    fun languageChanged() {
        if (language != Texts.language) reloadEverything()
    }

    /** What the core changed may show in more than the settings. */
    // parity: trackers.settings
    fun applySettingChange(effect: SettingChangeEffect) = when (effect) {
        SettingChangeEffect.NOTHING -> {}
        SettingChangeEffect.TRACKERS -> reload()
        SettingChangeEffect.PAGES -> contentRevision += 1
        SettingChangeEffect.EVERYTHING -> reloadEverything()
        SettingChangeEffect.LANGUAGE -> {
            reloadEverything()
            library?.takeIf { tracker?.account != null }?.let { scope.launch { it.refresh() } }
            Unit
        }
        SettingChangeEffect.HISTORY -> historyChanged()
        SettingChangeEffect.DEMO -> VendettaApp.context.switchDemo()
    }

    companion object {
        suspend fun open(context: Context): AppModel {
            // Opening the library reads files, and after an update it may rewrite them.
            val core = withContext(Dispatchers.IO) {
                Logbook.start()
                val config = Config(Demo.folder.apply { mkdirs() }.path, unpackTrackers(context).path, Locale.getDefault().toLanguageTag(), Demo.isOn)
                // parity: reader.unfolded
                Vendetta(Device(context), config, ExtensionHost).also { if (context.packageManager.hasSystemFeature("android.hardware.sensor.hinge_angle")) it.setCanFold() }
            }
            setDateWriter(Dates.writer)
            return withContext(Dispatchers.Main) { AppModel(context, core) }
        }
    }
}

/** The core reads trackers from files, which the app's assets aren't. They only change with the app. */
private fun unpackTrackers(context: Context): File {
    val to = File(context.filesDir, "trackers")
    val done = File(context.filesDir, "trackers.version")
    val version = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime.toString()
    if (done.exists() && done.readText() == version) return to
    to.deleteRecursively()
    fun copy(path: String, file: File) {
        val inside = context.assets.list(path).orEmpty()
        if (inside.isEmpty()) {
            context.assets.open(path).use { from -> file.outputStream().use(from::copyTo) }
        } else {
            file.mkdirs()
            inside.forEach { copy("$path/$it", File(file, it)) }
        }
    }
    copy("trackers", to)
    done.writeText(version)
    return to
}

val LocalApp = staticCompositionLocalOf<AppModel> { error("no app") }
val app: AppModel @Composable @ReadOnlyComposable get() = LocalApp.current
