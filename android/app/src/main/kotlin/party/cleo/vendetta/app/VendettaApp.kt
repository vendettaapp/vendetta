package party.cleo.vendetta.app

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import coil3.SingletonImageLoader
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import party.cleo.vendetta.design.imageLoader
import party.cleo.vendetta.settings.AppLock

class VendettaApp : Application(), SingletonImageLoader.Factory {
    /** Null while it opens. */
    var model by mutableStateOf<Result<AppModel>?>(null)
        private set
    /** Whoever needs the app first starts it: its window, or Android for something in the background. The others get the same one. */
    suspend fun start(): Result<AppModel> = starting.await()
    private val starting by lazy {
        MainScope().async {
            val opened = runCatching { AppModel.open(this@VendettaApp) }
            opened.onSuccess { app ->
                AppLock.start()
                app.scope.launch {
                    failure { app.updateTrackers(false) }
                    failure { app.checkExtensions() }?.let { Logbook.add("no look for source updates: ${it.detail}") }
                }
            }
            opened.also { model = it }
        }
    }

    override fun onCreate() {
        super.onCreate()
        context = this
    }

    override fun newImageLoader(context: Context) = imageLoader(context)

    companion object {
        lateinit var context: VendettaApp
            private set
    }
}
