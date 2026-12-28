package party.cleo.vendetta.sources

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.view.ViewGroup
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.app.WebCookies
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette

/** Loads the refused url in a web view and waits until the site lets it through. */
@SuppressLint("SetJavaScriptEnabled")
class SiteCheckPage(val url: HttpUrl, val view: WebView) {
    val result = CompletableDeferred<Boolean>()
    var onInteractionNeeded: () -> Unit = {}
    private val scope = MainScope()
    private var isRefused = false
    /** The refusal comes before the page starts, or after it on older web views. */
    private var willBeRefused = false

    init {
        view.settings.javaScriptEnabled = true
        view.settings.domStorageEnabled = true
        view.settings.userAgentString = SiteCheck.userAgent
        view.webViewClient = object : WebViewClient() {
            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) { isRefused = willBeRefused }

            override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
                val isCheck = response.responseHeaders.orEmpty().any { (name, value) -> name.equals("cf-mitigated", true) && value == "challenge" }
                if (!request.isForMainFrame || !isCheck) return
                isRefused = true
                willBeRefused = true
                onInteractionNeeded()
            }

            override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                if (request.isForMainFrame && SiteCheck.visiblePage !== this@SiteCheckPage) finish(false)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                willBeRefused = false
                if (!isRefused) waitForClearance()
            }
        }
    }

    fun load() = view.loadUrl(url.toString())

    fun finish(isSolved: Boolean) {
        scope.cancel()
        result.complete(isSolved)
    }

    private fun waitForClearance() {
        scope.launch {
            // The clearance can arrive a moment after the page. Some sites open up without giving one.
            repeat(5) { if (WebCookies.clearanceCookies(url).isEmpty()) delay(200) }
            WebCookies.flush()
            if (!isRefused) finish(true)
        }
    }
}

@Composable
fun SiteCheckScreen(page: SiteCheckPage) = WebDialog({ page.finish(false) }) {
    SheetBar(
        T.siteCheck.siteCheck,
        leading = { BarTextButton(T.common.cancel) { page.finish(false) } },
        trailing = { BarIconButton(T.siteCheck.reload, R.drawable.ic_refresh) { page.load() } },
    )
    WebView(page.view, T.siteCheck.explained(page.url.host))
}

/** A website over everything else. */
@Composable
internal fun WebDialog(close: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, dismissOnClickOutside = false, decorFitsSystemWindows = false)) {
        TouchIndicators.ShowInDialog()
        val view = LocalView.current
        val isDark = palette.isDark
        LaunchedEffect(isDark) {
            val window = (view.parent as DialogWindowProvider).window
            window.setDimAmount(0f)
            WindowCompat.getInsetsController(window, view).run {
                isAppearanceLightStatusBars = !isDark
                isAppearanceLightNavigationBars = !isDark
            }
        }
        Column(Modifier.fillMaxSize().background(palette.background).systemBarsPadding(), content = content)
    }
}

/** The page, below what there is to say about it. */
@Composable
internal fun ColumnScope.WebView(view: WebView, text: String) {
    Text(text, Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 12.dp), style = Fonts.footnote, color = palette.muted, textAlign = TextAlign.Center)
    AndroidView({ view.also { (it.parent as? ViewGroup)?.removeView(it) } }, Modifier.fillMaxWidth().weight(1f))
}
