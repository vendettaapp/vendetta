package party.cleo.vendetta.sources

import android.annotation.SuppressLint
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.net.toUri
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.WebCookies
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.SheetBar

/** The website of a source, inside the app. Who signs in there does so for the source as well, because both share their cookies. */
// parity: sources.website
object SourceWebsite {
    var visibleUrl by mutableStateOf<String?>(null)
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun SourceWebsiteScreen(address: String) {
    val context = LocalContext.current
    val close = { SourceWebsite.visibleUrl = null }
    val view = remember(address) {
        // Not every device has a web view.
        runCatching { WebView(context) }.getOrNull()?.apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.userAgentString = SiteCheck.userAgent
            // Links stay in it.
            webViewClient = WebViewClient()
            loadUrl(address)
        }
    }
    if (view == null) return LaunchedEffect(address) {
        Browser.open(context, address)
        close()
    }
    DisposableEffect(view) {
        onDispose {
            WebCookies.flush()
            view.destroy()
        }
    }
    WebDialog(close) {
        BackHandler { if (view.canGoBack()) view.goBack() else close() }
        SheetBar(
            address.toUri().host.orEmpty(),
            leading = { BarTextButton(T.common.done, onClick = close) },
            trailing = {
                Menu({
                    Item(T.siteCheck.reload, R.drawable.ic_refresh) { view.reload() }
                    Item(T.siteCheck.forgetWebsite, R.drawable.ic_delete, destructive = true) {
                        WebCookies.deleteFor(address)
                        view.loadUrl(address)
                    }
                }) { show -> BarIconButton(T.common.more, R.drawable.ic_more_vert, onClick = show) }
            },
        )
        WebView(view, T.siteCheck.readWithYourAccount)
    }
}
