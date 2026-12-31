package party.cleo.vendetta.downloads

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.BatteryManager
import android.provider.DocumentsContract
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.DeviceLoad
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.app.short
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.AutoDownload
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.DeviceConditions
import party.cleo.vendetta.core.Download
import party.cleo.vendetta.core.DownloadedSeries
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.RoundEnd
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.WorkLoop
import party.cleo.vendetta.settings.Notifications
import party.cleo.vendetta.sources.Document
import party.cleo.vendetta.sources.documents

/** Works through the core's queue: chapters to download, and sources to find. The core decides what comes next. */
// parity: downloads, downloads.pause, downloads.order, downloads.queue
class DownloadManager(private val app: AppModel) {
    /** Goes up when the queue or a download changes. */
    var revision by mutableIntStateOf(0)
        private set
    /** Why no chapter is downloaded although some are pending. */
    var pauseReason by mutableStateOf<String?>(null)
        private set
    /** Whether pending downloads could continue if the user allowed mobile data. */
    var needsMobileDataPermission by mutableStateOf(false)
        private set
    var isRunning = false
        private set
    private val workLoop = WorkLoop()
    private var retryJob: Job? = null

    init {
        app.scope.launch { Connection.collectChanges {
            app.core.onNetworkChanged()
            app.scope.launch { run("the connection changed") }
        } }
        app.scope.launch { DeviceLoad.collectChanges { if (!DeviceLoad.isHot) app.scope.launch { run("the temperature changed") } } }
        app.scope.launch {
            val charger = object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) { run("the charger was connected") }
            }
            VendettaApp.context.registerReceiver(charger, IntentFilter(Intent.ACTION_POWER_CONNECTED))
            // As long as this library is the open one.
            try { awaitCancellation() } finally { VendettaApp.context.unregisterReceiver(charger) }
        }
    }

    private val deviceConditions get() = DeviceConditions(
        isOffline = Connection.isOffline, isMetered = Connection.isExpensive, isHot = DeviceLoad.isHot,
        isCharging = VendettaApp.context.getSystemService(BatteryManager::class.java).isCharging, freeBytes = VendettaApp.context.filesDir.usableSpace.toULong(),
        isReading = app.reader != null,
    )

    /** For changes that the core made to the downloads by itself. */
    fun refresh() { revision += 1 }

    fun states(tracker: String, series: String): Map<String, DownloadState> {
        revision
        return app.core.logErrors { downloadStates(tracker, series) }.orEmpty()
    }

    fun add(chapters: List<Chapter>, item: SeriesItem, tracker: String) {
        app.core.showErrors { downloadChapters(tracker, item, chapters) } ?: return
        revision += 1
        run("the user added chapters")
        // Its progress shows there.
        app.scope.launch { Notifications.requestPermissionOnce() }
    }
    /** For chapters of which only the ids are known. */
    fun addReleased(chapters: List<String>, item: SeriesItem, tracker: String) {
        app.scope.launch {
            try { app.core.downloadReleasedChapters(tracker, item, chapters) } catch (e: CoreException) { return@launch e.tell() }
            revision += 1
            run("the user added new chapters")
            Notifications.requestPermissionOnce()
        }
    }
    /** Downloads the next chapters of each of these series, or all unread ones. */
    fun add(series: List<String>, chapters: AutoDownload, tracker: String) {
        app.core.showErrors { downloadSeries(tracker, series, chapters) } ?: return
        run("the user added chapters of several series")
        app.scope.launch { Notifications.requestPermissionOnce() }
    }
    fun remove(tracker: String? = null, series: String? = null, chapters: List<String> = emptyList()) {
        app.core.showErrors { removeDownloads(tracker, series, chapters) }
        revision += 1
    }
    /** Read downloads that can be removed. Null when there are none. */
    // parity: downloads.space
    suspend fun finishedDownloads() = app.runInBackground { logErrors { finishedDownloads() } }
    /** Downloads of series that no library has. Null when there are none. */
    // parity: downloads.not-in-library
    suspend fun downloadsNotInLibrary() = app.runInBackground { logErrors { downloadsNotInLibrary() } }
    fun removeFinished() = removeInBackground { removeFinishedDownloads() }
    fun removeNotInLibrary() = removeInBackground { removeDownloadsNotInLibrary() }
    private fun removeInBackground(work: Vendetta.() -> Unit) {
        app.scope.launch {
            app.runInBackground { showErrors(work) }
            revision += 1
        }
    }
    /** Whether the user has paused the downloads. */
    val isPaused: Boolean
        get() {
            revision
            return app.core.logErrors { areDownloadsPaused() } == true
        }
    fun setPaused(isPaused: Boolean) {
        app.core.showErrors { setDownloadsPaused(isPaused) }
        revision += 1
        if (!isPaused) run("the user continued downloads")
    }
    /** Allows mobile data, but only for the downloads that are pending now. */
    // parity: downloads.mobile-once
    fun useMobileData() = editQueue("the user allowed mobile data once") { allowMobileDataOnce() }
    fun cancelAll() {
        app.core.showErrors { cancelDownloads() }
        revision += 1
    }
    fun prioritize(download: Download) {
        app.core.showErrors { prioritizeDownload(download.tracker, download.item.id, download.chapter) }
        revision += 1
    }
    /** Downloads the chapters that are missing for series with auto-download. */
    // parity: downloads.keep-ready
    fun queueAutoDownloads(tracker: String) { app.scope.launch { runAutoDownloads(tracker) } }
    suspend fun runAutoDownloads(tracker: String) {
        failure { app.runInBackground { queueAutoDownloads(tracker) } }?.let { Logbook.add(LogLevel.PROBLEM, LogArea.DOWNLOADS, "Couldn't look for what to download: ${it.logText}") }
        // Also for downloads that were pending before.
        withContext(Dispatchers.Main) { run("the library was checked for chapters to download") }
    }
    /** Runs the downloads while the app is closed, until they are done or have to stop. */
    suspend fun runUntilDone(canContinue: () -> Boolean) = withContext(Dispatchers.Main) {
        run("a check in the background")
        while (isRunning && canContinue()) delay(1000)
    }
    /** The progress or the result of saving chapters to a folder, by series. */
    val saveProgress = mutableStateMapOf<Pair<String, String>, String>()
    /** Writes downloaded chapters into a folder outside of the app. */
    // parity: downloads.save
    fun save(series: DownloadedSeries, folder: Uri) {
        val (key, chapters) = (series.tracker to series.item.id) to series.chapters
        app.scope.launch {
            failure {
                val known = withContext(Dispatchers.IO) { documents(folder).associateBy { it.name } }
                chapters.forEachIndexed { index, chapter ->
                    saveProgress[key] = T.downloads.saving(number = index + 1, total = chapters.size)
                    withContext(Dispatchers.IO) { save(series, chapter, folder, known) }
                }
                saveProgress[key] = T.downloads.saved(chapters.size)
            }?.let {
                saveProgress.remove(key)
                it.tell()
            }
        }
    }
    private fun save(series: DownloadedSeries, chapter: String, folder: Uri, known: Map<String, Document>) {
        val (draft, resolver) = File(VendettaApp.context.cacheDir, "saving").apply { mkdirs() } to VendettaApp.context.contentResolver
        val file = File(draft, app.core.saveChapter(series.tracker, series.item.id, chapter, draft.path))
        try {
            val parent = DocumentsContract.buildDocumentUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
            // With another kind, Android may add an ending of its own.
            val to = known[file.name]?.uri ?: DocumentsContract.createDocument(resolver, parent, "application/octet-stream", file.name)
            val output = to?.let { resolver.openOutputStream(it, "wt") } ?: throw IOException(T.android.theFileCantBeWritten)
            output.use { out -> file.inputStream().use { it.copyTo(out) } }
        } finally { file.delete() }
    }
    fun retry() {
        app.core.showErrors { retryDownloads() }
        revision += 1
        run("the user tries failed downloads again")
    }
    /** Asks failed sources again, after the user has fixed something about them. */
    fun retrySources() {
        app.core.showErrors { retrySources() }
        run("failed sources are asked again")
    }
    /** Changes the queue, then continues with it. */
    fun editQueue(reason: String, edit: Vendetta.() -> Unit) {
        app.core.showErrors(edit)
        run(reason)
    }
    /** Removes read downloads after a chapter was closed, if the user wants that. */
    fun cleanUpAfterReading(tracker: String, series: String) {
        app.core.logErrors { cleanUpAfterReading(tracker, series) }
        revision += 1
    }

    /** Only on the main thread, as everything here. `reason` is for the log, in English. */
    fun run(reason: String) {
        // The caller may have added downloads.
        revision += 1
        retryJob?.cancel()
        if (!workLoop.request()) return
        isRunning = true
        app.core.beginWork(reason)
        app.scope.launch {
            var end: RoundEnd
            do {
                workLoop.beginRound()
                pauseReason = null
                needsMobileDataPermission = false
                coroutineScope { repeat(workLoop.workerCount().toInt()) { launch { failure { runWorker() }?.let { pauseReason = it.short } } } }
                end = workLoop.endRound()
            } while (end.runsAgain)
            DownloadService.stop()
            isRunning = false
            end.retryAfterSeconds?.let(::scheduleRetry)
            revision += 1
        }
    }
    private suspend fun runWorker() {
        while (true) {
            val step = app.runInBackground { runPendingWork(deviceConditions) }
            if (!step.hasMoreWork) {
                pauseReason = step.waitingReason
                needsMobileDataPermission = step.needsMobileDataPermission
                return workLoop.workerEnded(step)
            }
            if (!step.didWork) continue
            val total = DownloadService.total
            val progress = app.runInBackground { logErrors { downloadProgress(total) } }
            if (progress?.current != null) {
                DownloadService.start()
                DownloadService.show(progress)
            }
            revision += 1
            if (step.hasLinkedSource) app.linksChanged()
        }
    }
    /** Runs again after some seconds, when a source that was down may be asked again. */
    private fun scheduleRetry(seconds: UInt) {
        retryJob?.cancel()
        retryJob = app.scope.launch {
            delay(seconds.toLong() * 1000)
            run("the wait after an error is over")
        }
    }
}
