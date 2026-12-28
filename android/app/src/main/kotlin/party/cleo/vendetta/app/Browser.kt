package party.cleo.vendetta.app

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.discordUrl
import party.cleo.vendetta.core.issueUrl
import party.cleo.vendetta.settings.AppSettings

/** Shows websites on top of the app, when the user likes it that way. */
// parity: app.links
object Browser {
    fun open(context: Context, url: String) {
        val address = Uri.parse(url)
        if (address.scheme?.lowercase() !in listOf("http", "https")) return
        if (Demo.isOn) {
            Demo.website = url
            return
        }
        try {
            if (AppSettings.options.opensLinksInApp) CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(context, address)
            else context.startActivity(Intent(Intent.ACTION_VIEW, address))
        } catch (_: ActivityNotFoundException) {
            Logbook.add(LogLevel.WARNING, LogArea.APP, "No app opens $url")
        }
    }

    /** To the browser itself, which can download, or to the app that an address belongs to. */
    fun openExternally(context: Context, url: String) {
        if (Demo.isOn) return open(context, url)
        try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } catch (_: ActivityNotFoundException) { Logbook.add(LogLevel.WARNING, LogArea.APP, "No app opens $url") }
    }
    fun openReport(context: Context, hasLog: Boolean) = openExternally(context, issueUrl(hasLog))
    fun openDiscord(context: Context) = openExternally(context, discordUrl())

    fun share(context: Context, url: String) {
        context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url), null))
    }

    /** Android itself shows that it was copied. */
    fun copy(context: Context, text: String) = context.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(android.content.ClipData.newPlainText(null, text))
}
