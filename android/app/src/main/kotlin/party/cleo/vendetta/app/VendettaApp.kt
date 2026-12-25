package party.cleo.vendetta.app

import android.app.Application
import android.content.Context
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import coil3.SingletonImageLoader
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.conscrypt.Conscrypt
import party.cleo.vendetta.design.imageLoader
import party.cleo.vendetta.settings.AppLock
import java.security.Security

class VendettaApp : Application(), SingletonImageLoader.Factory {
    /** Null while it opens. */
    var model by mutableStateOf<Result<AppModel>?>(null)
        private set
    /** Whoever needs the app first starts it: its window, or Android for something in the background. The others get the same one. */
    suspend fun start(): Result<AppModel> = (starting ?: open().also { starting = it }).await()
    private var starting: Deferred<Result<AppModel>>? = null
    private val scope = MainScope()
    private fun open(): Deferred<Result<AppModel>> =
        scope.async {
            val opened = runCatching { AppModel.open(this@VendettaApp) }
            opened.onSuccess { app ->
                AppLock.start()
                app.scope.launch { failure { app.greet() } }
                app.scope.launch {
                    failure { app.updateTrackers(false) }
                    failure { app.checkExtensions() }?.let { Logbook.add("no look for source updates: ${it.detail}") }
                }
            }
            opened.also { model = it }
        }

    fun switchDemo() {
        val old = model?.getOrNull() ?: return
        old.closeSheet()
        scope.launch {
            // The settings fade away first.
            delay(400)
            old.scope.cancel()
            Demo.set(!Demo.isOn)
            starting = open()
            starting?.await()
        }
    }

    override fun onCreate() {
        super.onCreate()
        context = this
        // Android itself has no TLS 1.3 before 10, and some websites take nothing older.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) Security.insertProviderAt(Conscrypt.newProvider(), 1)
    }

    override fun newImageLoader(context: Context) = imageLoader(context)

    companion object {
        lateinit var context: VendettaApp
            private set
    }
}
