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
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.core.Download

/** Does nothing itself. Android lets the app go on while this runs, and shows that it does. */
// parity: downloads.activity
class DownloadService : Service() {
    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        makeChannel()
        try {
            ServiceCompat.startForeground(this, NOTE, note(null), if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0)
        } catch (_: IllegalStateException) {
            // The app left the screen before this got its turn.
            stopSelf()
        }
        return START_NOT_STICKY
    }
    override fun onDestroy() {
        super.onDestroy()
        isOn = false
    }
    /** Android's limit for one day. */
    override fun onTimeout(startId: Int, type: Int) = stopSelf()

    companion object {
        private const val CHANNEL = "downloads"
        private const val NOTE = 1
        private var isOn = false
        private val manager get() = VendettaApp.context.getSystemService(NotificationManager::class.java)
        private fun makeChannel() = manager.createNotificationChannel(NotificationChannel(CHANNEL, T.downloads.downloads, NotificationManager.IMPORTANCE_LOW))
        /** Android's settings show it, so it follows the language. */
        fun rename() { if (manager.getNotificationChannel(CHANNEL) != null) makeChannel() }
        private val context: Context get() = VendettaApp.context
        private val intent get() = Intent(context, DownloadService::class.java)

        fun start() {
            if (isOn) return
            // Only an app on screen may start one.
            try {
                context.startService(intent)
                isOn = true
            } catch (_: IllegalStateException) {}
        }
        /** How far the chapter is that is being fetched. */
        fun show(download: Download) { if (isOn) context.getSystemService(NotificationManager::class.java).notify(NOTE, note(download)) }
        private fun note(download: Download?) = NotificationCompat.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_download).setOnlyAlertOnce(true).setOngoing(true)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentTitle(download?.item?.title ?: T.android.downloadingChapters).setContentText(download?.run { listOfNotNull(name, progress).joinToString(" · ") })
            .setProgress(download?.pages?.toInt() ?: 0, download?.done?.toInt() ?: 0, download == null || download.pages == 0u)
            .setContentIntent(PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)).build()
        fun stop() {
            context.stopService(intent)
            isOn = false
        }
    }
}
