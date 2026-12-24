package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.AvailableTracker
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Something that can be added. */
@Composable
fun RowScope.OfferLine(offer: AvailableTracker, size: Dp, style: TextStyle, enabled: Boolean, add: () -> Unit) {
    if (offer.iconUrl != null) RemoteImage(offer.iconUrl, Modifier.size(size).clip(RoundedCornerShape(size * 0.24f))) else TrackerIcon(offer.iconPath, size)
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
        Text(offer.name, style = style)
        Text(if (offer.version == null) T.common.needsVendetta(offer.needsAppVersion.orEmpty()) else offer.description, style = Fonts.caption, color = palette.muted)
        offer.repositoryName?.let { Text(T.common.fromPlace(it), style = Fonts.caption2, color = palette.muted) }
    }
    Pill(T.common.add, Modifier.semantics { contentDescription = T.common.addNamed(offer.name) }, prominent = true, enabled = offer.version != null && enabled, onClick = add)
}

/** Trackers that haven't been added yet. */
class Offers(private val app: AppModel) {
    var installing by mutableStateOf<AvailableTracker?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    val available get() = app.core.quietly { availableTrackers() }.orEmpty().filter { offer -> app.trackers.none { it.id == offer.id } }

    fun add(tracker: AvailableTracker) {
        installing = tracker
        app.scope.launch {
            error = failure { app.install(tracker) }
            installing = null
        }
    }
}

@Composable
fun rememberOffers(): Offers {
    val app = app
    return remember { Offers(app) }
}

fun LazyListScope.availableTrackers(offers: Offers) {
    val available = offers.available
    if (available.isEmpty()) return
    group(footer = offers.error?.detail) {
        available.forEach { tracker ->
            row {
                FormLine {
                    OfferLine(tracker, 44.dp, Fonts.headline, offers.installing == null) { offers.add(tracker) }
                }
            }
        }
    }
}
