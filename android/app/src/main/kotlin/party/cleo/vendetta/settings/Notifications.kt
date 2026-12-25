package party.cleo.vendetta.settings

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Demo
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.NewChapters

/** Tells about chapters that came out while the app is closed. What counts as new is the core's part. */
// parity: notifications
object Notifications {
    private const val NAME = "chapters"
    private const val TRACKER = "tracker"
    private const val SERIES = "series"
    private const val OFFERED = "notifications.offered"
    private val context: Context get() = VendettaApp.context
    private val manager get() = NotificationManagerCompat.from(context)

    /** Android picks the moments. */
    fun schedule() {
        // What is planned is for the reader's own library.
        if (Demo.isOn) return
        val work = WorkManager.getInstance(context)
        if (!AppSettings.options.notifiesChapters) {
            work.cancelUniqueWork(NAME)
            return
        }
        val request = PeriodicWorkRequestBuilder<ChapterCheck>(4, TimeUnit.HOURS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).setInitialDelay(1, TimeUnit.HOURS)
        // Its time stays, but it is remembered by the name of its class, which an update of the app can change.
        work.enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.UPDATE, request.build())
    }

    /** Asks the reader when they never decided. Fails when the app may not send any. */
    suspend fun ask() {
        if (Build.VERSION.SDK_INT >= 33) MainActivity.current?.allow(Manifest.permission.POST_NOTIFICATIONS)
        if (!manager.areNotificationsEnabled()) throw CoreException.Internal(T.android.notificationsAreTurnedOff)
    }

    /** Asks once, for what is nice to have. */
    suspend fun offer() {
        val preferences = context.getSharedPreferences("app", Context.MODE_PRIVATE)
        if (Build.VERSION.SDK_INT < 33 || manager.areNotificationsEnabled() || preferences.getBoolean(OFFERED, false)) return
        preferences.edit { putBoolean(OFFERED, true) }
        MainActivity.current?.allow(Manifest.permission.POST_NOTIFICATIONS)
    }

    private fun makeChannel() = manager.createNotificationChannel(NotificationChannel(NAME, T.settings.newChapters, NotificationManager.IMPORTANCE_DEFAULT))
    /** Android's settings show it, so it follows the language. */
    fun rename() { if (manager.getNotificationChannel(NAME) != null) makeChannel() }

    @SuppressLint("MissingPermission")
    fun send(new: NewChapters, tracker: String) {
        if (!manager.areNotificationsEnabled()) return
        makeChannel()
        // A later one about the same series takes its place.
        val tag = "$tracker ${new.item.id}"
        val open = Intent(context, MainActivity::class.java).putExtra(TRACKER, tracker).putExtra(SERIES, new.item.id)
        manager.notify(
            tag, 0,
            NotificationCompat.Builder(context, NAME).setSmallIcon(R.drawable.ic_book_fill).setContentTitle(new.title).setContentText(new.text).setAutoCancel(true)
                .setContentIntent(PendingIntent.getActivity(context, tag.hashCode(), open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)).build(),
        )
    }

    /** One was tapped. */
    fun opened(intent: Intent, app: AppModel) {
        if (Demo.isOn) return
        app.show(intent.getStringExtra(SERIES) ?: return, intent.getStringExtra(TRACKER) ?: return)
    }
}

class ChapterCheck(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        if (Demo.isOn) return Result.success()
        val app = VendettaApp.context.start().getOrNull() ?: return Result.failure()
        for (tracker in app.trackers.filter { it.account != null }) {
            if (isStopped || !AppSettings.options.notifiesChapters) break
            // Goes on when Android stops this, because a login that is being renewed would be lost.
            app.scope.launch {
                failure { app.ask { newChapters(tracker.id) }.forEach { Notifications.send(it, tracker.id) } }?.let { Logbook.add("couldn't look for new chapters: ${it.detail}") }
            }.join()
        }
        return Result.success()
    }
}
