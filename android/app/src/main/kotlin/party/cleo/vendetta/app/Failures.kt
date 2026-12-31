package party.cleo.vendetta.app

import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.downloads.DownloadsScreen
import party.cleo.vendetta.settings.MatureContentSettingScreen
import party.cleo.vendetta.sources.SiteCheck
import party.cleo.vendetta.sources.SourceWebsite
import party.cleo.vendetta.sources.SourcesScreen

/** What went wrong where nothing else has a place for it. The app shows it on top of whatever is open. */
object Problems {
    var open by mutableStateOf<CoreException?>(null)
}

/** Writes down what an alert says, so that it can be found in the log. */
fun CoreException.logAlert() {
    if (this !is CoreException.Cancelled) Logbook.add(LogLevel.PROBLEM, LogArea.APP, "Shown to the user: ${describeError(this).title}. Cause: $logText")
}

fun CoreException.tell() {
    if (this is CoreException.Cancelled) return
    logAlert()
    // It can come from something that is being drawn.
    Handler(Looper.getMainLooper()).post { Problems.open = this }
}

val CoreException.title get() = describeError(this).title
val CoreException.detail get() = describeError(this).text
/** Everything, for below a form. */
val CoreException.sentences get() = describeError(this).sentences
/** For where there is room for a line. */
val CoreException.short get() = describeError(this).summary

/** The page of a bot check, when one is in the way. */
val CoreException.check get() = (this as? CoreException.Challenge)?.url

/** What Android lets the app do. */
fun openSystemSettings() {
    val context = MainActivity.current ?: return
    context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
}

/** Goes there. */
fun RecoveryTarget.take(app: AppModel, perform: ActionHandler) {
    when (this) {
        is RecoveryTarget.Challenge -> app.scope.launch {
            SiteCheck.open(url)
            app.downloads.retrySources()
        }
        is RecoveryTarget.Website -> SourceWebsite.visibleUrl = url
        is RecoveryTarget.Sources -> perform.open(Place.Own { SourcesScreen() })
        is RecoveryTarget.Server -> perform.open(Place.Own { SourcesScreen(id) })
        is RecoveryTarget.SystemSettings -> openSystemSettings()
        is RecoveryTarget.Downloads -> perform.open(Place.Own { DownloadsScreen(null) })
        is RecoveryTarget.MatureContentSetting -> perform.open(Place.Own { MatureContentSettingScreen() })
    }
}
