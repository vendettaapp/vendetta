package party.cleo.vendetta.downloads

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.Download
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.Notifications

/** Keeps fetching chapters that wait for it, one after the other. What to do is the core's part. */
// parity: downloads, downloads.pause, downloads.order
class Downloads(private val app: AppModel) {
    /** Goes up with every step. */
    var changes by mutableIntStateOf(0)
        private set
    /** Why nothing happens although chapters wait. */
    var pause by mutableStateOf<String?>(null)
        private set
    private var isRunning = false
    private var again = false

    init { Connection.watch { app.scope.launch { run() } } }

    fun states(tracker: String, series: String): Map<String, DownloadState> {
        changes
        return app.core.quietly { downloadStates(tracker, series) }.orEmpty()
    }

    fun add(chapters: List<Chapter>, item: SeriesItem, tracker: String) {
        app.core.attempt { downloadChapters(tracker, item, chapters) } ?: return
        changes += 1
        run()
        // Its progress shows there.
        app.scope.launch { Notifications.offer() }
    }
    fun remove(tracker: String? = null, series: String? = null, chapters: List<String> = emptyList()) {
        app.core.attempt { removeDownloads(tracker, series, chapters) }
        changes += 1
    }
    /** By the reader, until they go on. */
    val isPaused: Boolean
        get() {
            changes
            return app.core.quietly { downloadsPaused() } == true
        }
    fun setPaused(isPaused: Boolean) {
        app.core.attempt { pauseDownloads(isPaused) }
        changes += 1
        if (!isPaused) run()
    }
    fun cancelAll() {
        app.core.attempt { cancelDownloads() }
        changes += 1
    }
    fun first(download: Download) {
        app.core.attempt { downloadNext(download.tracker, download.item.id, download.chapter) }
        changes += 1
    }
    /** Gets what is missing of series that should always have chapters here. */
    fun keepReady(tracker: String) {
        app.scope.launch {
            failure {
                if (!app.ask { keepReady(tracker) }) return@failure
                changes += 1
                run()
            }
        }
    }
    fun retry() {
        app.core.attempt { retryDownloads() }
        changes += 1
        run()
    }
    /** After a chapter was closed. */
    fun tidy(tracker: String, series: String) {
        app.core.quietly { removeReadDownloads(tracker, series) }
        changes += 1
    }

    fun run() {
        if (isRunning) {
            again = true
            return
        }
        isRunning = true
        app.scope.launch {
            do {
                again = false
                val problem = failure { work() }
                if (problem != null) pause = problem.detail
            } while (again)
            DownloadService.stop()
            isRunning = false
            changes += 1
        }
    }
    private suspend fun work() {
        pause = null
        while (true) {
            if (Connection.isExpensive && !AppSettings.options.downloadsOnMobile) {
                pause = T.downloads.waitingForWiFi
                return
            }
            if (!app.ask { continueDownloads() }) return
            DownloadService.start()
            app.ask { downloads() }.firstOrNull { it.state is DownloadState.Loading }?.let(DownloadService::show)
            changes += 1
        }
    }
}
