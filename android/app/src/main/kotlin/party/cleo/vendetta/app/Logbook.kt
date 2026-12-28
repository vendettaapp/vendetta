package party.cleo.vendetta.app

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.PowerManager
import android.system.ErrnoException
import android.util.Log
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.FileProvider
import androidx.core.content.edit
import java.io.File
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.LogSharing
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.core.exportLog
import party.cleo.vendetta.core.logCrash
import party.cleo.vendetta.core.shortLog
import party.cleo.vendetta.core.startLog
import party.cleo.vendetta.core.systemLogText
import party.cleo.vendetta.core.writeLog

/** What the app did. The core writes it to a file, so that it is still there after a crash. */
// parity: settings.log
object Logbook {
    private val context get() = VendettaApp.context
    private const val LAST_EXIT_KEY = "exits seen"

    /** Reads files. Until then nothing is written. */
    private val startedAt by lazy {
        startLog(File(context.filesDir, "log").path, "Vendetta ${BuildConfig.VERSION_NAME} on Android ${Build.VERSION.RELEASE}, ${Build.MANUFACTURER} ${Build.MODEL}")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) logPreviousExits()
    }
    fun start() = startedAt

    /** `message` is in English. The core removes private data from it, but titles only if `markTitle` was used. */
    fun add(level: LogLevel, area: LogArea, message: String) {
        when (level) {
            LogLevel.PROBLEM -> Log.e("Vendetta", systemLogText(message))
            LogLevel.WARNING -> Log.w("Vendetta", systemLogText(message))
            LogLevel.NORMAL -> Log.i("Vendetta", systemLogText(message))
            LogLevel.DETAIL -> {}
        }
        writeLog(level, area, message)
    }

    /** Has to come before anything can go wrong. Android then ends the app as usual. */
    fun catchCrashes() {
        val usual = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            runCatching {
                start()
                logCrash("The app crashed: ${Log.getStackTraceString(error).ifEmpty { error.toString() }}")
            }
            usual?.uncaughtException(thread, error)
        }
    }

    /** Android knows how the app ended the last times, also when it couldn't say so itself. */
    private fun logPreviousExits() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        val preferences = context.getSharedPreferences("app", Context.MODE_PRIVATE)
        val seen = preferences.getLong(LAST_EXIT_KEY, 0)
        val ends = context.getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(null, 0, 10).filter { it.timestamp > seen }
        preferences.edit { putLong(LAST_EXIT_KEY, ends.maxOfOrNull { it.timestamp } ?: seen) }
        for (end in ends.reversed()) {
            val (level, why) = when (end.reason) {
                ApplicationExitInfo.REASON_CRASH -> LogLevel.PROBLEM to "it crashed"
                ApplicationExitInfo.REASON_CRASH_NATIVE -> LogLevel.PROBLEM to "it crashed in the core"
                ApplicationExitInfo.REASON_ANR -> LogLevel.PROBLEM to "it didn't answer"
                ApplicationExitInfo.REASON_INITIALIZATION_FAILURE -> LogLevel.PROBLEM to "it couldn't start"
                ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> LogLevel.WARNING to "it used too much"
                ApplicationExitInfo.REASON_LOW_MEMORY -> LogLevel.WARNING to "there was no memory left"
                ApplicationExitInfo.REASON_USER_REQUESTED, ApplicationExitInfo.REASON_USER_STOPPED -> LogLevel.NORMAL to "the user closed it"
                ApplicationExitInfo.REASON_EXIT_SELF -> LogLevel.NORMAL to "it was done"
                ApplicationExitInfo.REASON_PERMISSION_CHANGE -> LogLevel.NORMAL to "a permission changed"
                ApplicationExitInfo.REASON_SIGNALED -> LogLevel.NORMAL to "Android ended it with signal ${end.status}"
                else -> LogLevel.NORMAL to "Android had reason ${end.reason}"
            }
            // Where it hung. The rest is about threads that waited.
            val trace = if (end.reason != ApplicationExitInfo.REASON_ANR) null
            else runCatching { end.traceInputStream?.bufferedReader()?.useLines { all -> all.dropWhile { !it.startsWith("\"main\"") }.takeWhile(String::isNotBlank).take(40).joinToString("\n") } }.getOrNull()
            val state = if (end.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE) "on the screen" else "in the background"
            val details = listOfNotNull(end.description?.takeIf { it.isNotBlank() }, "$state, ${end.pss / 1000} MB of memory").joinToString(", ")
            add(level, LogArea.APP, listOfNotNull("The app ended at ${Instant.ofEpochMilli(end.timestamp)} because $why ($details)", trace).joinToString("\n"))
        }
    }

    /** What only the app knows about the device. None of it says who the user is. */
    private fun deviceFacts(): List<String> {
        val power = context.getSystemService(PowerManager::class.java)
        val installer = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) context.packageManager.getInstallSourceInfo(context.packageName).installingPackageName
            else @Suppress("DEPRECATION") context.packageManager.getInstallerPackageName(context.packageName)
        }.getOrNull()
        val isRestricted = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && context.getSystemService(ActivityManager::class.java).isBackgroundRestricted
        val offset = ZoneId.systemDefault().rules.getOffset(Instant.now()).totalSeconds
        return listOf(
            "Time zone: UTC${if (offset >= 0) "+" else ""}${offset / 3600.0}",
            "Installed: ${if (installer == null) "from a file or by an unknown app" else "by $installer"}, ${if (BuildConfig.DEBUG) "debug" else "release"} version, ${Build.SUPPORTED_ABIS.firstOrNull()}",
            "Notifications: ${if (NotificationManagerCompat.from(context).areNotificationsEnabled()) "allowed" else "not allowed"}. Background: ${if (isRestricted) "restricted by the user" else "allowed"}. " +
                "Battery optimization: ${if (power.isIgnoringBatteryOptimizations(context.packageName)) "off" else "on"}. Battery saver: ${if (power.isPowerSaveMode) "on" else "off"}",
            "Storage free: ${context.filesDir.usableSpace / 1_000_000_000} GB",
        )
    }
    private fun facts(): List<String> {
        val app = context.model?.getOrNull() ?: return deviceFacts() + "The library isn't open"
        return deviceFacts() + app.core.logFacts()
    }

    /** As a file, because it can be longer than what Android passes on as text. */
    suspend fun share(context: Context, sharing: LogSharing) {
        val address = withContext(Dispatchers.IO) {
            val folder = File(context.cacheDir, "shared/log").apply { mkdirs() }
            FileProvider.getUriForFile(context, "${BuildConfig.APPLICATION_ID}.shared", File(folder, "Vendetta log.txt").apply { writeText(exportLog(sharing, facts())) })
        }
        context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_STREAM, address).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null))
    }
    /** The newest part of it, to paste into a report. */
    suspend fun shortText(): String = withContext(Dispatchers.IO) { shortLog(facts()) }
}

/** For the log, in English. What Android says about files has their names in it, so of its own errors only the kind is used. */
val Throwable.logText: String get() = when (this) {
    is CoreException -> describeError(this).logText
    is ErrnoException -> "error $errno"
    else -> listOfNotNull(javaClass.simpleName, cause?.takeIf { it !== this }?.logText).joinToString(", because of ")
}
