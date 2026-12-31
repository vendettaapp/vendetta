package party.cleo.vendetta.downloads

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.DownloadProgress
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel

/** Does nothing itself. Android lets the app go on while this runs, and shows that it does. */
// parity: downloads.activity
class DownloadService : Service() {
    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        createChannel()
        try {
            ServiceCompat.startForeground(this, NOTIFICATION_ID, notification(), if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0)
            Logbook.add(LogLevel.NORMAL, LogArea.DOWNLOADS, "The service that keeps downloads running begins")
        } catch (e: IllegalStateException) {
            Logbook.add(LogLevel.WARNING, LogArea.DOWNLOADS, "Android refuses the service that keeps downloads running: ${e.logText}")
            // The app left the screen before this got its turn.
            stopSelf()
        }
        return START_NOT_STICKY
    }
    override fun onDestroy() {
        super.onDestroy()
        Logbook.add(LogLevel.NORMAL, LogArea.DOWNLOADS, "The service that keeps downloads running ends")
        isRunning = false
        total = 0u
        // The notification stays if progress was shown before Android refused to let this run in the foreground.
        manager.cancel(NOTIFICATION_ID)
    }
    /** Android's limit for one day. */
    override fun onTimeout(startId: Int, type: Int) {
        Logbook.add(LogLevel.WARNING, LogArea.DOWNLOADS, "Android ends the service that keeps downloads running, because it ran for as long as is allowed in a day")
        stopSelf()
    }

    companion object {
        private const val CHANNEL = "downloads"
        private const val NOTIFICATION_ID = 1
        private var isRunning = false
        /** How many chapters there are since it began. */
        var total = 0u
            private set
        private val manager get() = VendettaApp.context.getSystemService(NotificationManager::class.java)
        private fun createChannel() = manager.createNotificationChannel(NotificationChannel(CHANNEL, T.downloads.downloads, NotificationManager.IMPORTANCE_LOW))
        /** Android's settings show it, so it follows the language. */
        fun updateChannelName() { if (manager.getNotificationChannel(CHANNEL) != null) createChannel() }
        private val context: Context get() = VendettaApp.context
        private val intent get() = Intent(context, DownloadService::class.java)

        fun start() {
            if (isRunning) return
            // Only an app on screen may start one.
            try {
                context.startService(intent)
                isRunning = true
            } catch (e: IllegalStateException) { Logbook.add(LogLevel.WARNING, LogArea.DOWNLOADS, "Android doesn't start the service that keeps downloads running: ${e.logText}") }
        }
        fun show(progress: DownloadProgress) {
            if (!isRunning) return
            total = progress.total
            manager.notify(NOTIFICATION_ID, notification(progress.current?.title, progress.current?.text, progress.percent.toInt()))
        }
        private fun notification(title: String? = null, text: String? = null, percent: Int? = null) = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_download).setOnlyAlertOnce(true).setOngoing(true)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentTitle(title ?: T.android.downloadingChapters)
            .setContentText(text)
            .setProgress(100, percent ?: 0, percent == null)
            .setContentIntent(PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)).build()
        fun stop() {
            context.stopService(intent)
            isRunning = false
            total = 0u
            // Android may not have created the service yet, and then `onDestroy` isn't called.
            manager.cancel(NOTIFICATION_ID)
        }
    }
}
