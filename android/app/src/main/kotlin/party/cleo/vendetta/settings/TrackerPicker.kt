package party.cleo.vendetta.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.ActionHandler
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.AppSheet
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SettingsScreen
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable

/** The current tracker's icon. Opens the settings, or a menu of the trackers when it is held, and always stands in the same corner. */
// parity: app.icon, app.switch-tracker
@Composable
fun TrackerButton(tracker: Tracker) {
    val app = app
    val isPrivate = AppSettings.options.isPrivate
    // An icon button would cut off the marks at the corners.
    LongPressMenu(menu = {
        app.trackers.forEach { other ->
            Item(other.name, checked = other.id == tracker.id, picture = { TrackerIcon(other.iconPath, 24.dp) }) { if (other.id != tracker.id) app.select(other) }
        }
        Gap()
        Item(T.trackers.addATracker, R.drawable.ic_add) { app.sheet = AppSheet.Trackers }
        // No mark at the icon itself: there it would look like news from the tracker.
        if (app.extensionUpdates > 0) Item(T.trackers.sourceUpdatesAvailable, R.drawable.ic_download) { app.sheet = AppSheet.Sources }
    }) { hold -> Box(Modifier.size(48.dp).pressable(onHold = hold) { app.sheet = AppSheet.Settings }.semantics {
        contentDescription = T.trackers.settings
        stateDescription = if (isPrivate) T.trackers.privateReadingIsOn else ""
    }, Alignment.Center) {
        Box {
            TrackerIcon(tracker.iconPath, 30.dp)
            if (isPrivate) {
                Box(Modifier.align(Alignment.BottomEnd).offset(5.dp, 5.dp).size(18.dp).background(color(SettingsScreen.PRIVACY.color())!!, CircleShape), Alignment.Center) {
                    Symbol(R.drawable.ic_visibility_off_fill, size = 12.dp, tint = Color.White)
                }
            }
        }
    } }
}

/** The trackers that were added, to switch between, and the way to more. */
fun LazyListScope.trackerRows(app: AppModel, perform: ActionHandler, done: () -> Unit) = group(T.trackers.trackers, T.settingsMenu.tapOneForItsOwn) {
    app.trackers.forEach { tracker ->
        row {
            FormRowLayout(onClick = { perform.open(Place.Own { TrackerScreen(tracker.id, null, done) }) }) {
                TrackerIcon(tracker.iconPath, 40.dp)
                LabelValueLayout(Modifier.weight(1f), label = { RowTitles(tracker.name, if (tracker.canLogin) tracker.account?.name ?: T.trackers.notSignedIn else null, style = Fonts.headline) }) {
                    // With only one there is nothing to tell apart.
                    if (app.trackers.size > 1 && tracker.id == app.tracker.id) Text(T.trackers.inUse, style = Fonts.subheadline, color = palette.muted)
                }
                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
            }
        }
    }
    row {
        FormRowLayout(onClick = {
            perform.open(Place.Own { MoreTrackersScreen() })
        }) {
            Box(Modifier.size(40.dp), Alignment.Center) { Symbol(R.drawable.ic_add, tint = palette.link) }
            Text(T.trackers.addATracker, Modifier.weight(1f), color = palette.link)
            Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
        }
    }
}

@Composable
fun MoreTrackersScreen() {
    val offers = rememberTrackerInstaller()
    val perform = LocalActionHandler.current
    Screen(T.trackers.addATracker) { padding ->
        LazyColumn(contentPadding = padding) {
            availableTrackers(offers)
            repositoriesLink(perform)
        }
    }
}

@Composable
fun RemoveTracker(tracker: Tracker, failed: (CoreException) -> Unit, onClosed: () -> Unit) {
    val app = app
    ConfirmDialog(
        T.common.removeQuestion(tracker.name), if (tracker.account == null) T.trackers.youCanAddItAgain else T.trackers.signsOutToo(tracker.name),
        T.common.remove, onClosed = onClosed,
    ) { app.scope.launch { failure { app.remove(tracker.id) }?.let(failed) } }
}
