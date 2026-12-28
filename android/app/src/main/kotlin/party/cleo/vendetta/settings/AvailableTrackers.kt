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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.short
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.AvailableTracker
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Something that can be added. */
@Composable
fun RowScope.AvailableTrackerRow(item: AvailableTracker, size: Dp, style: TextStyle, enabled: Boolean, add: () -> Unit) {
    if (item.iconUrl != null) RemoteImage(item.iconUrl, Modifier.size(size).clip(RoundedCornerShape(size * 0.24f))) else TrackerIcon(item.iconPath, size)
    LabelValueLayout(Modifier.weight(1f), isAtEnd = true, {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(item.name, style = style)
            Text(if (item.version == null) T.common.needsVendetta(item.needsAppVersion.orEmpty()) else item.description, style = Fonts.caption, color = palette.muted)
            item.repositoryName?.let { Text(T.common.fromPlace(it), style = Fonts.caption2, color = palette.muted) }
        }
    }) { Pill(T.common.add, name = T.common.addNamed(item.name), prominent = true, enabled = item.version != null && enabled, onClick = add) }
}

/** Trackers that haven't been added yet. */
class TrackerInstaller(private val app: AppModel) {
    var installing by mutableStateOf<AvailableTracker?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    val available get() = app.core.logErrors { fetchAvailableTrackers() }.orEmpty().filter { item -> app.trackers.none { it.id == item.id } }

    fun add(tracker: AvailableTracker) {
        installing = tracker
        app.scope.launch {
            error = failure { app.install(tracker) }
            installing = null
        }
    }
}

@Composable
fun rememberTrackerInstaller(): TrackerInstaller {
    val app = app
    return remember { TrackerInstaller(app) }
}

fun LazyListScope.availableTrackers(offers: TrackerInstaller) {
    val available = offers.available
    if (available.isEmpty()) return
    group(footer = offers.error?.short) {
        available.forEach { tracker ->
            row {
                FormRowLayout {
                    AvailableTrackerRow(tracker, 44.dp, Fonts.headline, offers.installing == null) { offers.add(tracker) }
                }
            }
        }
    }
}
