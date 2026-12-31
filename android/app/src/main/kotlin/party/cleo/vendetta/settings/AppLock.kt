package party.cleo.vendetta.settings

import android.app.Activity
import android.app.KeyguardManager
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlin.coroutines.resume
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import party.cleo.vendetta.R
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.DialogSystemBars
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette

/** Hides everything behind the device's own lock. */
// parity: app.lock
object AppLock {
    /** The name of the device's screen lock. */
    val authenticationName get() = T.android.screenLock

    var isLocked by mutableStateOf(false)
        private set
    var isAsking by mutableStateOf(false)
        private set
    /** What is said about a device without a screen lock, if anything. */
    var missingLock by mutableStateOf<MissingLock?>(null)
    /** With `mayContinue`, something is locked already, and the user can open it anyway. */
    class MissingLock(val mayContinue: Boolean) { var isContinued = false }
    val hasScreenLock get() = VendettaApp.context.getSystemService(KeyguardManager::class.java).isDeviceSecure
    private var leftAt by mutableStateOf<Long?>(null)
    /** How often the app was left. */
    var departureCount by mutableIntStateOf(0)
        private set
    private val options get() = AppSettings.options

    fun start() { if (options.usesAppLock) isLocked = true }

    fun entered() {
        val away = leftAt?.let { SystemClock.elapsedRealtime() - it }
        leftAt = null
        if (options.usesAppLock && away != null && away >= options.lockDelay.toLong() * 1000) isLocked = true
    }
    fun left() {
        // Older Androids ask on a screen of their own, which also leaves the app.
        if (isAsking && Build.VERSION.SDK_INT < 30) return
        leftAt = SystemClock.elapsedRealtime()
        departureCount += 1
        if (options.usesAppLock && options.lockDelay == 0u) isLocked = true
    }

    /** Hides the app's screenshot in the list of recent apps. */
    fun setCovered(activity: Activity, isCovered: Boolean) {
        if (Build.VERSION.SDK_INT >= 33) activity.setRecentsScreenshotEnabled(!isCovered)
        else activity.window.setFlags(if (isCovered) WindowManager.LayoutParams.FLAG_SECURE else 0, WindowManager.LayoutParams.FLAG_SECURE)
    }

    /**
     * Waits until the app is unlocked. Requests from outside of the app don't start behind the lock, and may arrive before
     * it's known whether the user was away for too long.
     */
    suspend fun waitUntilUnlocked() { snapshotFlow { isLocked || leftAt != null }.first { !it } }

    /** Without a screen lock, [LockView] says so instead. */
    suspend fun unlock() { if (isLocked && !isAsking && hasScreenLock && authenticate(T.lock.unlockVendetta)) isLocked = false }
    fun openWithoutScreenLock() { if (!hasScreenLock) isLocked = false }

    /** Whether something can be locked. If not, says why. */
    fun canLock(): Boolean {
        if (!hasScreenLock) missingLock = MissingLock(mayContinue = false)
        return hasScreenLock
    }

    /** Asks for the device's screen lock. If it was removed, says that nothing is protected, and lets the user decide. */
    suspend fun authenticate(reason: String): Boolean {
        val activity = MainActivity.current ?: return false
        if (!hasScreenLock) {
            val question = MissingLock(mayContinue = true)
            missingLock = question
            snapshotFlow { missingLock }.first { it !== question }
            return question.isContinued
        }
        isAsking = true
        try {
            return if (Build.VERSION.SDK_INT >= 30) showPrompt(activity, reason) else activity.authenticate(reason)
        } finally {
            isAsking = false
        }
    }

    @androidx.annotation.RequiresApi(30)
    private suspend fun showPrompt(activity: Activity, reason: String) = suspendCancellableCoroutine { continuation ->
        val cancel = CancellationSignal()
        continuation.invokeOnCancellation { cancel.cancel() }
        BiometricPrompt.Builder(activity).setTitle(reason)
            .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL).build()
            .authenticate(cancel, activity.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = continuation.resume(true)
                override fun onAuthenticationError(code: Int, message: CharSequence) { if (continuation.isActive) continuation.resume(false) }
            })
    }
}

/** Older Androids ask on a screen of their own. */
@Suppress("DEPRECATION")
private suspend fun MainActivity.authenticate(reason: String) = suspendCancellableCoroutine { continuation ->
    val screen = getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent(reason, null)
    val question = activityResultRegistry.register("lock", ActivityResultContracts.StartActivityForResult()) { if (continuation.isActive) continuation.resume(it.resultCode == Activity.RESULT_OK) }
    continuation.invokeOnCancellation { question.unregister() }
    question.launch(screen)
}

/** Says that the device has no screen lock. */
@Composable
fun MissingLockDialog() {
    val missing = AppLock.missingLock ?: return
    val close = { AppLock.missingLock = null }
    if (missing.mayContinue) ConfirmDialog(T.android.noScreenLock, T.lock.nothingIsProtected, T.lock.continueAnyway, destructive = false, onClosed = close) { missing.isContinued = true }
    else NoticeDialog("${T.android.noScreenLock}\n${T.lock.needsDeviceLock}", close)
}

/** In a window of its own, above sheets and the reader. */
@Composable
fun LockView() {
    val scope = rememberCoroutineScope()
    /** Goes up to put it on top again. */
    var turn by remember { mutableIntStateOf(0) }
    /** The user can change it in the system settings and come back. */
    var hasScreenLock by remember { mutableStateOf(AppLock.hasScreenLock) }
    LifecycleResumeEffect(Unit) {
        hasScreenLock = AppLock.hasScreenLock
        scope.launch { AppLock.unlock() }
        onPauseOrDispose {}
    }
    key(turn) { Dialog({ MainActivity.current?.moveTaskToBack(true) }, DialogProperties(dismissOnClickOutside = false, usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        TouchIndicators.ShowInDialog()
        DialogSystemBars(palette.isDark)
        // Something that opens later, such as the message that a download failed, would be above it.
        val isInFront = LocalWindowInfo.current.isWindowFocused
        var wasInFront by remember { mutableStateOf(false) }
        LaunchedEffect(isInFront) { if (isInFront) wasInFront = true else if (wasInFront && !AppLock.isAsking) turn += 1 }
        Column(Modifier.fillMaxSize().background(palette.background), Arrangement.spacedBy(20.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Symbol(R.drawable.ic_lock_fill, size = 44.dp, tint = palette.muted)
            if (!hasScreenLock) {
                Column(Modifier.padding(horizontal = 32.dp).widthIn(max = 420.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                    Text(T.android.noScreenLock, style = Fonts.headline, textAlign = TextAlign.Center)
                    Text(T.lock.nothingIsProtected, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
                }
                Pill(T.lock.continueAnyway, prominent = true, height = 48.dp) { AppLock.openWithoutScreenLock() }
            } else if (!AppLock.isAsking) Pill(T.lock.unlock, prominent = true, height = 48.dp) { scope.launch { AppLock.unlock() } }
        }
    } }
}
