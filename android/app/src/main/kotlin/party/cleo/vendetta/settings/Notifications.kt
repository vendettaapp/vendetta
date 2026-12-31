package party.cleo.vendetta.settings

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.Demo
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.NewChapters
import party.cleo.vendetta.core.NewsDigest
import party.cleo.vendetta.widgets.Widgets

/** Tells about chapters that came out while the app is closed. What counts as new is the core's part. */
// parity: notifications
object Notifications {
    private const val NAME = "chapters"
    private const val LATER = "chaptersLater"
    private const val TRACKER_EXTRA = "tracker"
    private const val SERIES_EXTRA = "series"
    private const val LATEST_CHAPTER_EXTRA = "upTo"
    private const val PERMISSION_REQUESTED_KEY = "notifications.offered"
    private val context: Context get() = VendettaApp.context
    private val manager get() = NotificationManagerCompat.from(context)

    /** Android picks the moments. */
    fun schedule() {
        // What is planned is for the user's own library.
        if (Demo.isOn) return
        val work = WorkManager.getInstance(context)
        if (VendettaApp.context.model?.getOrNull()?.core?.logErrors { shouldCheckInBackground() } != true) {
            work.cancelUniqueWork(NAME)
            work.cancelUniqueWork(LATER)
            return
        }
        val hours = AppSettings.options.checkIntervalHours.toLong().takeIf { it > 0 } ?: 4
        val request = PeriodicWorkRequestBuilder<ChapterCheck>(hours, TimeUnit.HOURS).setConstraints(connected).setInitialDelay(1, TimeUnit.HOURS)
        // Its time stays, but it is remembered by the name of its class, which an update of the app can change.
        work.enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.UPDATE, request.build())
    }

    /** The time in seconds before which Android won't start the next check, unless it has passed. */
    suspend fun nextCheck(): Long? {
        val planned = WorkManager.getInstance(context).getWorkInfosForUniqueWorkFlow(NAME).first().firstOrNull { it.state == WorkInfo.State.ENQUEUED }
        // Long.MAX_VALUE is a time that isn't known.
        return planned?.nextScheduleTimeMillis?.takeIf { it > System.currentTimeMillis() && it != Long.MAX_VALUE }?.div(1000)
    }

    private val connected get() = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    // parity: notifications.time
    /** Looks once more when notifications may come again. What was found until then is found again. */
    fun checkAt(time: Long) {
        val request = OneTimeWorkRequestBuilder<ChapterCheck>().setConstraints(connected).setInitialDelay((time - System.currentTimeMillis() / 1000).coerceAtLeast(0) + 1, TimeUnit.SECONDS)
        WorkManager.getInstance(context).enqueueUniqueWork(LATER, ExistingWorkPolicy.REPLACE, request.build())
    }

    /** Asks the user when they never decided. Fails when the app may not send any. */
    suspend fun requestPermission() {
        if (Build.VERSION.SDK_INT >= 33) MainActivity.current?.requestPermission(Manifest.permission.POST_NOTIFICATIONS)
        Logbook.add(LogLevel.NORMAL, LogArea.NOTIFICATIONS, "Notifications are ${if (manager.areNotificationsEnabled()) "allowed" else "not allowed"}")
        if (!manager.areNotificationsEnabled()) throw CoreException.Internal(T.android.notificationsAreTurnedOff)
    }

    /** Asks once, for what is nice to have. */
    suspend fun requestPermissionOnce() {
        val preferences = context.getSharedPreferences("app", Context.MODE_PRIVATE)
        if (Build.VERSION.SDK_INT < 33 || manager.areNotificationsEnabled() || preferences.getBoolean(PERMISSION_REQUESTED_KEY, false)) return
        preferences.edit { putBoolean(PERMISSION_REQUESTED_KEY, true) }
        MainActivity.current?.requestPermission(Manifest.permission.POST_NOTIFICATIONS)
    }

    private fun createChannel() = manager.createNotificationChannel(NotificationChannel(NAME, T.settings.newChapters, NotificationManager.IMPORTANCE_DEFAULT))
    /** Android's settings show it, so it follows the language. */
    fun updateChannelName() { if (manager.getNotificationChannel(NAME) != null) createChannel() }

    /** Whether the user took it away in Android's settings, for the app or for these alone. */
    val isBlocked get() = !manager.areNotificationsEnabled() || manager.getNotificationChannel(NAME)?.importance == NotificationManager.IMPORTANCE_NONE

    @SuppressLint("MissingPermission")
    suspend fun send(new: NewChapters, tracker: String) {
        if (!isAllowed()) return
        createChannel()
        // A later one about the same series takes its place.
        val tag = "$tracker ${new.item.id}"
        val open = Intent(context, MainActivity::class.java).putExtra(TRACKER_EXTRA, tracker).putExtra(SERIES_EXTRA, new.item.id)
        val once = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val notification = NotificationCompat.Builder(context, NAME).setSmallIcon(R.drawable.ic_book_fill).setContentTitle(new.title).setContentText(new.text).setAutoCancel(true)
            .setContentIntent(PendingIntent.getActivity(context, tag.hashCode(), open, once))
            // parity: notifications.cover
            .setLargeIcon(new.cover?.let { coverImage(it) })
        // parity: notifications.read
        new.latestChapter?.let { upTo ->
            val markReadIntent = Intent(context, ReadNews::class.java).putExtra(TRACKER_EXTRA, tracker).putExtra(SERIES_EXTRA, new.item.id).putExtra(LATEST_CHAPTER_EXTRA, upTo)
            val action = NotificationCompat.Action.Builder(null, T.chapters.markAsRead, PendingIntent.getBroadcast(context, tag.hashCode(), markReadIntent, once))
            notification.addAction(action.setAuthenticationRequired(true).build())
        }
        manager.notify(tag, 0, notification.build())
    }
    private fun isAllowed() = manager.areNotificationsEnabled().also {
        if (!it) Logbook.add(LogLevel.WARNING, LogArea.NOTIFICATIONS, "A notification isn't shown, because Android doesn't allow them")
    }
    /** All in one, which opens the app. */
    @SuppressLint("MissingPermission")
    fun sendDigest(digest: NewsDigest, tracker: String) {
        if (!isAllowed()) return
        createChannel()
        val open = PendingIntent.getActivity(context, tracker.hashCode(), Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val notification = NotificationCompat.Builder(context, NAME).setSmallIcon(R.drawable.ic_book_fill).setContentTitle(digest.title).setContentText(digest.text.lineSequence().first())
            .setStyle(NotificationCompat.BigTextStyle().bigText(digest.text)).setAutoCancel(true).setContentIntent(open)
        manager.notify(tracker, 0, notification.build())
    }
    private suspend fun coverImage(cover: String): Bitmap? {
        val request = ImageRequest.Builder(context).data(cover).size(256).allowHardware(false).build()
        return withTimeoutOrNull(10_000) { SingletonImageLoader.get(context).execute(request) as? SuccessResult }?.image?.toBitmap()
    }

    /** The button of one was tapped. */
    suspend fun markRead(intent: Intent) {
        val (tracker, series, upTo) = listOf(TRACKER_EXTRA, SERIES_EXTRA, LATEST_CHAPTER_EXTRA).map { intent.getStringExtra(it) ?: return }
        manager.cancel("$tracker $series", 0)
        val app = VendettaApp.context.start().getOrNull() ?: return
        failure { app.runInBackground { markNotifiedChaptersRead(tracker, series, upTo) } }?.let { Logbook.add(LogLevel.WARNING, LogArea.NOTIFICATIONS, "The tracker couldn't be told yet what was read: ${it.logText}") }
        app.readElsewhere()
        Widgets.update(app)
    }

    /** For when the library needs a migration first, which takes longer than a broadcast receiver may run. */
    fun markReadLater(intent: Intent) {
        val data = listOf(TRACKER_EXTRA, SERIES_EXTRA, LATEST_CHAPTER_EXTRA).associateWith { intent.getStringExtra(it) }
        manager.cancel("${data[TRACKER_EXTRA]} ${data[SERIES_EXTRA]}", 0)
        WorkManager.getInstance(context).enqueue(OneTimeWorkRequestBuilder<MarkReadWorker>().setInputData(Data.Builder().putAll(data).build()).build())
    }

    /** One was tapped. */
    suspend fun openSeries(intent: Intent, app: AppModel) {
        val (series, tracker) = (intent.getStringExtra(SERIES_EXTRA) ?: return) to (intent.getStringExtra(TRACKER_EXTRA) ?: return)
        AppLock.waitUntilUnlocked()
        if (Demo.isOn || app.core.logErrors { isSeriesLocked(tracker, series) } != false && !AppLock.authenticate(T.lock.unlock)) return
        app.show(series, tracker)
    }
}

class ReadNews : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (Demo.isOn) return
        val result = goAsync()
        MainScope().launch {
            try { if (VendettaApp.context.canStartQuickly()) Notifications.markRead(intent) else Notifications.markReadLater(intent) } finally { result.finish() }
        }
    }
}
class MarkReadWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        Notifications.markRead(Intent().apply { inputData.keyValueMap.forEach { (key, value) -> putExtra(key, value as? String) } })
        return Result.success()
    }
}

class ChapterCheck(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        if (Demo.isOn) return Result.success()
        val startedAt = System.currentTimeMillis()
        val app = VendettaApp.context.start().getOrNull() ?: return Result.failure()
        Logbook.add(LogLevel.NORMAL, LogArea.NOTIFICATIONS, "A check in the background begins")
        var dueAt: Long? = null
        for (tracker in app.trackers) {
            if (isStopped || app.core.logErrors { shouldCheckInBackground() } != true) break
            // Goes on when Android stops this, because a login that is being renewed would be lost.
            app.scope.launch {
                failure {
                    val news = app.runInBackground { fetchNewChapters(tracker.id, Dates.clock) }
                    val digest = news.digest
                    if (news.dueAt != null) dueAt = news.dueAt.takeIf { news.chapters.isNotEmpty() } ?: dueAt
                    else {
                        if (digest != null) Notifications.sendDigest(digest, tracker.id)
                        else if (AppSettings.options.notifiesNewChapters) news.chapters.forEach { Notifications.send(it, tracker.id) }
                        // Only now, as Android can end this at any moment.
                        app.runInBackground { markNewChaptersNotified(tracker.id) }
                    }
                }?.let { Logbook.add(LogLevel.PROBLEM, LogArea.NOTIFICATIONS, "Couldn't look for new chapters of ${tracker.id}: ${it.logText}") }
            }.join()
            app.downloads.runAutoDownloads(tracker.id)
        }
        dueAt?.let(Notifications::checkAt)
        Widgets.update(app)
        // As far as it gets. The rest waits for the app, or for the next time.
        app.downloads.runUntilDone { !isStopped }
        val reason = if (Build.VERSION.SDK_INT >= 31 && isStopped) " (reason $stopReason)" else ""
        Logbook.add(LogLevel.NORMAL, LogArea.NOTIFICATIONS, "The check in the background ${if (isStopped) "was ended by Android$reason" else "is done"} after ${(System.currentTimeMillis() - startedAt) / 1000} s")
        return Result.success()
    }
}
