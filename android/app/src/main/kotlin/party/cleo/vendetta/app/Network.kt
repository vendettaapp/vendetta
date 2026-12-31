package party.cleo.vendetta.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.PowerManager
import androidx.lifecycle.Lifecycle
import java.io.IOException
import java.net.UnknownHostException
import java.security.cert.CertificateException
import javax.net.ssl.SSLPeerUnverifiedException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SourceFault
import party.cleo.vendetta.core.isLocalNetworkHost
import party.cleo.vendetta.core.untrustedCertificateError

object Connection {
    private val manager by lazy { VendettaApp.context.getSystemService(ConnectivityManager::class.java) }
    val isOffline get() = manager.activeNetwork == null
    /** Whether the connection is metered. */
    val isExpensive get() = manager.isActiveNetworkMetered

    /** Says the same to screens that wait for it. */
    val reconnected = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** Calls [onChange] when there is a connection again, or one that is metered differently, until it is canceled: Android would retain the callback forever. */
    suspend fun collectChanges(onChange: () -> Unit) {
        val callback = object : ConnectivityManager.NetworkCallback() {
            private var known: Pair<Network, Boolean>? = null
            // Also comes with every change of the signal.
            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                val new = network to capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                if (new != known) {
                    onChange()
                    reconnected.tryEmit(Unit)
                }
                known = new
            }
            override fun onLost(network: Network) { known = null }
        }
        manager.registerDefaultNetworkCallback(callback)
        try { awaitCancellation() } finally { manager.unregisterNetworkCallback(callback) }
    }
}

/** Whether the device is hot or saves power. Then less is loaded ahead of time. */
// parity: app.strain
object DeviceLoad {
    // The system reports changes of these two. Asking takes about 1 ms each time, and the reader needs both for every page.
    @Volatile private var savesPower = false
    private val thermalStatus = MutableStateFlow(PowerManager.THERMAL_STATUS_NONE)
    init {
        val power = VendettaApp.context.getSystemService(PowerManager::class.java)
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) { savesPower = power.isPowerSaveMode }
        }
        VendettaApp.context.registerReceiver(receiver, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED))
        savesPower = power.isPowerSaveMode
        if (Build.VERSION.SDK_INT >= 29) {
            power.addThermalStatusListener { thermalStatus.value = it }
            thermalStatus.value = power.currentThermalStatus
        }
    }
    val isHigh get() = isHot || savesPower
    val isHot get() = thermalStatus.value >= PowerManager.THERMAL_STATUS_SEVERE
    /** Says when it is hotter or cooler, until it is canceled. */
    suspend fun collectChanges(changed: () -> Unit) { thermalStatus.collect { changed() } }
}

/** Access to servers in the local network. From Android 17 on, the user has to allow it. */
// parity: sources.home-network
object LocalNetwork {
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private val isDenied get() = Build.VERSION.SDK_INT >= 37 && VendettaApp.context.checkSelfPermission(PERMISSION) != PackageManager.PERMISSION_GRANTED
    fun isDenied(host: String) = isDenied && isLocalNetworkHost(host)

    /** Many things load at the same time, and one question is enough. They all wait for the answer. */
    @Volatile private var hasPrompted = false
    private val promptMutex = Mutex()
    fun resetPrompt() { hasPrompted = false }

    class LocalNetworkDeniedException : UnknownHostException("no access to the network at home") // not translated

    /** Asks if it has to, and fails when the answer is no. */
    fun requireAccess(host: String) {
        if (isDenied(host) && !runBlocking(Dispatchers.Main) { requestAccess() }) throw LocalNetworkDeniedException()
    }
    private suspend fun requestAccess(): Boolean = promptMutex.withLock {
        val activity = MainActivity.current?.takeIf { it.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) }
        if (!isDenied || hasPrompted || activity == null) return !isDenied
        hasPrompted = true
        activity.requestPermission(PERMISSION)
    }
}

/** Why nothing came back. */
val IOException.core: CoreException
    get() = when {
        this is LocalNetwork.LocalNetworkDeniedException -> CoreException.Source(SourceFault.LOCAL_NETWORK_DENIED, null, null)
        // The second is for a certificate of another host.
        cause is CertificateException || this is SSLPeerUnverifiedException -> untrustedCertificateError()
        else -> CoreException.Network(message ?: javaClass.simpleName, Connection.isOffline)
    }
