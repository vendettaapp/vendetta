package party.cleo.vendetta.app

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.Config
import party.cleo.vendetta.core.Continuation
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Extension
import party.cleo.vendetta.core.ImportFile
import party.cleo.vendetta.core.ImportPick
import party.cleo.vendetta.core.ImportReport
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SettingEffect
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.core.SourceServer
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Undo
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.chapterComments
import party.cleo.vendetta.downloads.Downloads
import party.cleo.vendetta.library.LibraryModel
import party.cleo.vendetta.reader.ReaderModel
import party.cleo.vendetta.reader.ReaderScreen
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.sources.ExtensionHost
import party.cleo.vendetta.sources.FilesModel
import party.cleo.vendetta.sources.SourceAccess

/** App-wide state. Everything durable lives in the Rust core. */
class AppModel private constructor(context: Context, val core: Vendetta) {
    private val preferences = context.getSharedPreferences("app", Context.MODE_PRIVATE)
    /** For work that goes on when its screen is closed. */
    val scope = MainScope()

    val downloads = Downloads(this)
    var trackers by mutableStateOf(emptyList<Tracker>())
        private set
    private var libraries = emptyMap<String, LibraryModel>()
    private var currentId by mutableStateOf(preferences.getString(Demo.key("tracker"), null))
    /** Goes up when a setting changes what trackers return, so that screens load again. */
    var generation by mutableIntStateOf(0)
        private set
    /** Goes up when something was read, so that screens show it. */
    var readings by mutableIntStateOf(0)
        private set
    /** Goes up when a series got another cover. */
    var covers by mutableIntStateOf(0)
        private set
    /** Extensions that have a newer version. */
    var extensionUpdates by mutableIntStateOf(0)
        private set
    /** Where comments come from, if anywhere. */
    var comments by mutableStateOf(emptyList<CommentsProvider>())
        private set
    /** The ones that show on chapters. */
    val chapterComments get() = comments.filter { it.onChapters == true }
    /** The servers that are set up. */
    var servers by mutableStateOf(emptyMap<SourcePlace, SourceServer>())
        private set
    /** Comics that the reader has as files. */
    val files = FilesModel(this)
    /** Where extensions run unless the reader set up something else. */
    val defaultPlace = core.defaultSourcePlace()
    /** Some versions of the app only read from elsewhere. */
    val runsSources get() = defaultPlace == SourcePlace.DEVICE

    /** What was opened on top of the tabs. */
    var sheet by mutableStateOf<AppSheet?>(null)
    fun closeSheet() {
        sheet = null
        // It lists what is in the settings.
        if (tracker.isBuiltIn) hidingChanged()
    }

    /** A newer version of the app, while it is offered. */
    var release by mutableStateOf<AppRelease?>(null)
    var offersDiscord by mutableStateOf(false)
    suspend fun greet() {
        if (core.quietly { isFirstStart() } == true) {
            offersDiscord = true
            return
        }
        val found = ask { findReleaseAtStart() } ?: return
        if (sheet == null && fullScreen == null) release = found
    }

    /** What fills the window, tabs too: the reader and the covers. */
    var fullScreen by mutableStateOf<(@Composable () -> Unit)?>(null)

    /** The app has one of its own, so there always is one. */
    val tracker get() = trackers.firstOrNull { it.id == currentId } ?: trackers.first()

    /** The current tracker's, if it keeps one. */
    val library get() = library(tracker)
    fun library(of: Tracker) = libraries[of.id]

    init {
        AppSettings.attach(core)
        show(core.trackers())
        reloadSources()
    }

    /** Asks the core away from the screen's thread. */
    suspend fun <T> ask(work: suspend Vendetta.() -> T): T = withContext(Dispatchers.Default) { core.work() }

    fun historyChanged() { readings += 1 }
    fun coversChanged() {
        covers += 1
        libraries.values.forEach { it.reload() }
        historyChanged()
    }
    /** What a menu of a series asks for, over everything else. */
    var categorizing by mutableStateOf<SeriesItem?>(null)
    var removing by mutableStateOf<SeriesItem?>(null)

    /** The last change, while it can still be taken back. */
    var undoable by mutableStateOf<Undo?>(null)
    fun offer(step: Undo?) { undoable = step ?: return }
    fun takeBack() {
        val step = undoable ?: return
        undoable = null
        core.attempt { undo(step) } ?: return
        librariesEdited()
        historyChanged()
        AppSettings.reload()
        if (hidden.isEmpty()) return
        hidden = emptySet()
        hidingChanged()
    }

    /** Lists of series have to load again, because others are hidden now. */
    fun hidingChanged() { generation += 1 }
    /** Goes up when the reader changed what is on a page. */
    var pageChanges by mutableIntStateOf(0)
        private set
    fun pageChanged() { pageChanges += 1 }

    /** What was hidden just now. The core leaves it out from the next time on. */
    private var hidden by mutableStateOf(emptySet<String>())
    fun wanted(items: List<SeriesItem>) = if (hidden.isEmpty()) items else items.filter { it.id !in hidden }
    fun hide(item: SeriesItem) {
        offer(core.attempt { setUnwanted(tracker.id, item, true) } ?: return)
        hidden += item.id
        AppSettings.reload()
    }
    fun showAgain(item: SeriesItem) {
        offer(core.attempt { setUnwanted(tracker.id, item, false) } ?: return)
        hidden -= item.id
        AppSettings.reload()
        hidingChanged()
    }
    /** The core changed more than one of them. */
    fun librariesEdited() = libraries.values.forEach { it.edited() }

    /** A series that something outside of the app asked for. The library opens it. */
    var asked by mutableStateOf<String?>(null)
    fun show(series: String, tracker: String) {
        val listed = core.listedSeries(this.tracker.id, tracker, series)
        if (listed == null) select(trackers.firstOrNull { it.id == tracker } ?: return)
        fullScreen = null
        sheet = null
        asked = listed ?: series
    }

    /** One that a source has. */
    fun showOfSource(series: String) { trackers.firstOrNull { it.isBuiltIn }?.let { show(series, it.id) } }

    /** A tab that was asked for from outside of the app. */
    var askedTab by mutableStateOf<TabContent?>(null)
    /** What holding the app's icon offers. */
    // parity: app.shortcuts
    fun openShortcut(name: String) {
        fullScreen = null
        sheet = null
        when (name) {
            "search" -> askedTab = TabContent.Search
            "library" -> askedTab = TabContent.Library
            "resume" -> {
                val last = core.quietly { history(tracker.id, "", 0u, 1u) }?.firstOrNull()?.item ?: return
                // Without anything left to read, its page says so.
                scope.launch { if (!continueReading(last)) asked = last.id }
            }
        }
    }


    /** Whether a series is about to be read. */
    var isStarting by mutableStateOf(false)
        private set
    var startError by mutableStateOf<CoreException?>(null)
    /** Goes up when a series got other sources. */
    var links by mutableIntStateOf(0)
        private set
    private val linked by derivedStateOf {
        links
        core.quietly { linkedSeries(tracker.id) }.orEmpty().toSet()
    }

    fun linksChanged() { links += 1 }
    /** What a source lists can be read there. */
    fun isLinked(series: String) = tracker.isBuiltIn && !series.startsWith("@") || series in linked

    fun read(reader: ReaderModel) { fullScreen = { ReaderScreen(reader) { fullScreen = null } } }

    /** Returns whether there was something left to read. */
    suspend fun continueReading(item: SeriesItem): Boolean {
        if (isStarting) return true
        val tracker = tracker
        var next: Continuation? = null
        isStarting = true
        try { startError = failure { next = ask { continueReading(tracker.id, item.id) } } } finally { isStarting = false }
        next?.let { read(ReaderModel(this, tracker.id, item, it.info.mature, it.info.reading, it.chapters, it.links, it.chapter)) }
        return next != null || startError != null
    }

    fun reload() { core.attempt { trackers() }?.let(::show) }
    private fun show(all: List<Tracker>) {
        libraries = all.filter { it.tracking != null }.associate { it.id to (libraries[it.id] ?: LibraryModel(it.id, this)) }
        trackers = all
        reloadComments()
    }
    private fun reloadComments() { comments = core.quietly { commentsProviders() }.orEmpty() }

    fun select(tracker: Tracker) {
        currentId = tracker.id
        preferences.edit { putString(Demo.key("tracker"), tracker.id) }
        // Changes on one tracker can reach the others.
        libraries[tracker.id]?.reload()
    }

    suspend fun signIn(tracker: Tracker) {
        ask { login(tracker.id) }
        signedIn(tracker)
    }
    /** For trackers that ask for a password or a token here. */
    suspend fun signIn(tracker: Tracker, name: String, secret: String) {
        ask { loginWith(tracker.id, name, secret) }
        signedIn(tracker)
    }
    private suspend fun signedIn(tracker: Tracker) {
        reload()
        libraries[tracker.id]?.refresh(force = true)
    }

    suspend fun signOut(tracker: Tracker) {
        ask { logout(tracker.id) }
        reload()
        libraries[tracker.id]?.reload()
    }

    /** Returns whether anyone was signed in until now. */
    fun loginEnded(id: String): Boolean {
        val wasSignedIn = trackers.any { it.id == id && it.account != null }
        reload()
        return wasSignedIn
    }

    suspend fun install(available: AvailableTracker) {
        val tracker = ask { installTracker(available.id, available.repository) }
        reload()
        select(tracker)
        sheet = null
    }

    /** Series and chapters then have other comments, or none. */
    suspend fun changeComments(change: suspend Vendetta.() -> Unit) {
        ask(change)
        reloadComments()
        generation += 1
    }

    /** Asks repositories for new tracker versions, at most once a day unless forced. */
    // parity: trackers.updates
    suspend fun updateTrackers(force: Boolean) {
        if (ask { updateTrackers(force) }.isEmpty()) return
        reload()
        generation += 1
    }

    // parity: sources.updates
    suspend fun checkExtensions() { extensionUpdates = ask { checkSourceUpdates() }.toInt() }
    fun found(extensions: List<Extension>, place: SourcePlace) {
        if (place == defaultPlace) extensionUpdates = extensions.count { it.installed && it.hasUpdate }
    }

    suspend fun connect(place: SourcePlace, address: String, user: String, password: String) {
        ask { connectSourceServer(place, address, user, password) }
        reloadSources()
    }
    suspend fun disconnect(place: SourcePlace) {
        ask { disconnectSourceServer(place) }
        reloadSources()
    }
    private fun reloadSources() {
        servers = listOf(SourcePlace.SERVER, SourcePlace.KOMGA).mapNotNull { place -> core.quietly { sourceServer(place) }?.let { place to it } }.toMap()
        SourceAccess.logins = core.quietly { sourceLogins() }.orEmpty()
    }

    suspend fun remove(id: String) {
        ask { removeTracker(id) }
        reload()
    }

    /** Everything may be different now. */
    suspend fun restore(backup: ByteArray): List<String> {
        val failed = ask { restoreBackup(backup) }
        reload()
        libraries.values.forEach { it.reload() }
        AppSettings.reload()
        generation += 1
        historyChanged()
        linksChanged()
        return failed
    }

    suspend fun finishImport(file: ImportFile, picks: List<ImportPick>, tracker: String): ImportReport {
        // A way back.
        ask { keepBackup() }
        val report = ask { finishImport(tracker, file, picks) }
        libraries[tracker]?.edited()
        historyChanged()
        linksChanged()
        return report
    }

    private var language = Texts.language
    /** Some names, and lines on pages, come from the core with their texts. */
    fun languageChanged() {
        if (language == Texts.language) return
        language = Texts.language
        reload()
        generation += 1
    }

    /** What the core changed may show in more than the settings. */
    // parity: trackers.settings
    fun changed(effect: SettingEffect) = when (effect) {
        SettingEffect.NOTHING -> {}
        SettingEffect.TRACKERS -> reload()
        SettingEffect.PAGES -> generation += 1
        SettingEffect.EVERYTHING -> {
            reload()
            generation += 1
        }
        SettingEffect.HISTORY -> historyChanged()
        SettingEffect.DEMO -> VendettaApp.context.switchDemo()
    }

    companion object {
        suspend fun open(context: Context): AppModel {
            // Opening the library reads files, and after an update it may rewrite them.
            val core = withContext(Dispatchers.IO) {
                val config = Config(Demo.folder.apply { mkdirs() }.path, unpackTrackers(context).path, Locale.getDefault().toLanguageTag(), Demo.isOn)
                Vendetta(Device(context), config, ExtensionHost)
            }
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
