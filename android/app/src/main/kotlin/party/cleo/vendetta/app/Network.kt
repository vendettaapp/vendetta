package party.cleo.vendetta.app

import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableSharedFlow

object Connection {
    private val manager by lazy { VendettaApp.context.getSystemService(ConnectivityManager::class.java) }
    val isOffline get() = manager.activeNetwork == null
    /** Whether loading costs something. */
    val isExpensive get() = manager.isActiveNetworkMetered

    /** Says the same to screens that wait for it. */
    val isBack = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** Says when there is a connection again, or one that costs something else. */
    fun watch(changed: () -> Unit) = manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
        private var known: Pair<Network, Boolean>? = null
        // Also comes with every change of the signal.
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
            val new = network to capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            if (new != known) {
                changed()
                isBack.tryEmit(Unit)
            }
            known = new
        }
        override fun onLost(network: Network) { known = null }
    })
}
