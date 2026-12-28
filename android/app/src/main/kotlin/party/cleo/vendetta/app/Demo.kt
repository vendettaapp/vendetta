package party.cleo.vendetta.app

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.edit
import androidx.core.net.toUri
import java.io.File
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.palette

/** Shows a library that is made up, to look around or to show the app. The core keeps it in a folder of its own, and nothing of the user's is opened meanwhile. */
// parity: app.demo
object Demo {
    private const val KEY = "demo"
    private val context get() = VendettaApp.context
    private val preferences = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)

    val isOn get() = preferences.getBoolean(KEY, false)
    /** What is kept outside of the core is kept twice. */
    fun key(name: String) = if (isOn) "demo $name" else name
    val folder get() = File(context.filesDir, if (isOn) "demo" else "data")

    fun setEnabled(isOn: Boolean) {
        preferences.edit(commit = true) { putBoolean(KEY, isOn) }
        // Each one starts anew.
        if (!isOn) return
        folder.deleteRecursively()
        preferences.edit { for (name in listOf("tracker", "backup folder")) remove(key(name)) }
    }

    /** A website, in a view that doesn't know the user: the browser would show the account that is signed in there. */
    var website by mutableStateOf<String?>(null)
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebsiteScreen(address: String) {
    val context = LocalContext.current
    val view = remember(address) {
        // Not every device has a web view.
        runCatching { WebView(context) }.getOrNull()?.apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            // Links stay in it.
            webViewClient = WebViewClient()
            loadUrl(address)
        }
    }
    if (view == null) return LaunchedEffect(address) {
        Browser.open(context, address)
        Demo.website = null
    }
    val close = {
        Demo.website = null
        view.destroy()
    }
    BackHandler { if (view.canGoBack()) view.goBack() else close() }
    Column(Modifier.fillMaxSize().background(palette.background).systemBarsPadding()) {
        SheetBar(address.toUri().host.orEmpty(), leading = { BarTextButton(T.common.close, onClick = close) })
        AndroidView({ view }, Modifier.fillMaxWidth().weight(1f))
    }
}
