package party.cleo.vendetta.app

import android.app.ActivityManager
import android.app.Application
import android.content.Context
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import coil3.SingletonImageLoader
import java.security.Security
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.conscrypt.Conscrypt
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LocalBackup
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.isMigrationPending
import party.cleo.vendetta.core.moveLibraryAside
import party.cleo.vendetta.core.restorePreUpdateLibrary
import party.cleo.vendetta.design.imageLoader
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings

class VendettaApp : Application(), SingletonImageLoader.Factory {
    /** Null while it opens. */
    var model by mutableStateOf<Result<AppModel>?>(null)
        private set
    /** How often a library was opened, because every library has its own screens. */
    var openCount = 0
        private set
    /** Continues the count of the last process. Compose finds the saved state of the screens by this number. */
    fun restoreOpenCount(saved: Int) { openCount = if (model == null) saved - 1 else saved }
    /** The first caller starts the app: its window, or Android for something in the background. The others get the same one. */
    suspend fun start(): Result<AppModel> = (starting ?: open().also { starting = it }).await()
    private var starting: Deferred<Result<AppModel>>? = null
    /** False if opening the library would start a migration. Android only gives widgets and broadcast receivers a few seconds. */
    suspend fun canStartQuickly() = starting?.isCompleted == true || !withContext(Dispatchers.IO) { isMigrationPending(Demo.folder.path) }
    val scope = MainScope()
    private fun open(prepare: suspend () -> Unit = {}): Deferred<Result<AppModel>> =
        scope.async {
            val opened = runCatching {
                prepare()
                AppModel.open(this@VendettaApp)
            }
            // The core knows the language, but not the one that was chosen in the library.
            opened.onFailure {
                Texts.reload()
                Logbook.add(LogLevel.PROBLEM, LogArea.LIBRARY, "The library couldn't be opened: ${it.logText}")
            }
            opened.onSuccess { app ->
                AppLock.start()
                app.scope.launch { failure { app.showStartupPrompts() } }
                app.scope.launch {
                    failure { app.updateTrackers(false) }
                    failure { app.checkExtensions() }?.let { Logbook.add(LogLevel.WARNING, LogArea.SOURCES, "Couldn't look for updates of sources: ${it.logText}") }
                }
            }
            opened.also {
                openCount += 1
                model = it
            }
        }

    /** After the library couldn't be opened. With [startsFresh], it is moved aside first, and a new one gets the backup [restoring]. With [restoresPreUpdate], the library from before the last update replaces it. */
    suspend fun reopenLibrary(startsFresh: Boolean = false, restoring: LocalBackup? = null, restoresPreUpdate: Boolean = false) {
        val opening = open {
            withContext(Dispatchers.IO) {
                if (startsFresh) moveLibraryAside(Demo.folder.path)
                if (restoresPreUpdate) restorePreUpdateLibrary(Demo.folder.path)
            }
        }.also { starting = it }
        // The screen that asks is gone as soon as it opened.
        scope.launch {
            val app = opening.await().getOrNull() ?: return@launch
            if (restoring != null) failure { app.restore(app.runInBackground { readLocalBackup(restoring.createdAt) }) }?.tell()
        }.join()
    }

    /** Buttons can still be tapped while the settings fade away. */
    private var isExchangingLibrary = false

    /** Exchanges the open library with one that was set aside. If that doesn't work, the same one opens again. */
    // parity: backup.earlier-libraries
    fun openSetAsideLibrary(setAsideAt: Long) {
        val old = model?.getOrNull() ?: return
        if (isExchangingLibrary) return
        isExchangingLibrary = true
        old.closeSheet()
        scope.launch {
            // The settings fade away first.
            delay(400)
            old.scope.cancel()
            model = null
            var error: CoreException? = null
            // Whatever else needs the library meanwhile waits for the new one.
            val opening = open { error = failure { withContext(Dispatchers.IO) { old.core.openSetAsideLibrary(setAsideAt) } } }
            starting = opening
            opening.await()
            isExchangingLibrary = false
            error?.tell()
        }
    }

    fun switchDemo() {
        val old = model?.getOrNull() ?: return
        if (isExchangingLibrary) return
        isExchangingLibrary = true
        old.closeSheet()
        scope.launch {
            // The settings fade away first.
            delay(400)
            old.scope.cancel()
            val old = AppSettings.options
            Demo.setEnabled(!Demo.isOn)
            starting = open()
            starting?.await()
            isExchangingLibrary = false
            // Screen recordings need it in both.
            AppSettings.update { it.copy(showsTouches = old.showsTouches, showsFrames = old.showsFrames) }
        }
    }

    override fun onCreate() {
        super.onCreate()
        context = this
        Logbook.catchCrashes()
        // Android itself has no TLS 1.3 before 10, and some websites take nothing older.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) Security.insertProviderAt(Conscrypt.newProvider(), 1)
    }

    override fun onLowMemory() {
        super.onLowMemory()
        val memory = ActivityManager.MemoryInfo().also(getSystemService(ActivityManager::class.java)::getMemoryInfo)
        Logbook.add(LogLevel.WARNING, LogArea.APP, "Android says that memory is running out, ${memory.availMem / 1_000_000} MB are left")
    }

    override fun newImageLoader(context: Context) = imageLoader(context)

    companion object {
        lateinit var context: VendettaApp
            private set
    }
}
