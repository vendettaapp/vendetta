package party.cleo.vendetta.app

import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import party.cleo.vendetta.core.CoreException

/** What went wrong where nothing else has a place for it. The app shows it on top of whatever is open. */
object Problems {
    var open by mutableStateOf<CoreException?>(null)
}

fun CoreException.tell() {
    Logbook.add("$title: $detail")
    if (this is CoreException.Cancelled) return
    // It can come from something that is being drawn.
    Handler(Looper.getMainLooper()).post { Problems.open = this }
}

val CoreException.title: String
    get() = when (this) {
        is CoreException.Network -> if (offline) T.failures.youreOffline else T.failures.couldntConnect
        is CoreException.Http -> when {
            status >= 500u -> T.failures.theSiteIsHavingTrouble
            status == 404.toUShort() -> T.failures.notFound
            else -> T.failures.somethingWentWrong
        }
        is CoreException.Plugin, is CoreException.Internal -> T.failures.somethingWentWrong
        is CoreException.RateLimited -> T.failures.tooManyRequests
        is CoreException.Challenge -> T.failures.theSiteWantsToCheck
        is CoreException.LoginRequired -> T.failures.signInAgain
        is CoreException.MissingPermission -> T.failures.aPermissionIsOff
        is CoreException.Cancelled -> T.failures.cancelled
        is CoreException.Incompatible -> T.failures.vendettaNeedsAnUpdate
    }

val CoreException.detail: String
    get() = when (this) {
        is CoreException.Network -> if (offline) T.failures.checkYourConnectionAndTry else reason
        is CoreException.Http -> T.failures.serverStatus(status)
        is CoreException.RateLimited -> T.failures.tryAgainIn(retryAfter.toInt())
        is CoreException.Challenge -> T.failures.openTheCheckAndAnswer
        is CoreException.LoginRequired -> T.failures.theLoginHasEndedYour
        is CoreException.MissingPermission -> T.failures.permissions(Texts.list(names.map(T.common::quoted)))
        is CoreException.Cancelled -> ""
        is CoreException.Plugin -> reason
        is CoreException.Internal -> reason
        is CoreException.Incompatible -> T.failures.needsVersion(required)
    }

/** The page of a bot check, when one is in the way. */
val CoreException.check get() = (this as? CoreException.Challenge)?.url
