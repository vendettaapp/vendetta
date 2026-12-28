package party.cleo.vendetta.settings

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import androidx.annotation.ColorRes
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.updateShortcuts
import party.cleo.vendetta.core.AppIcon
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Which icon the app has in the launcher. */
// parity: settings.app-icon
@Composable
fun AppIconScreen() {
    val app = app
    val context = LocalContext.current
    var chosen by remember { mutableStateOf(AppIcon.entries.firstOrNull { it.isOn(context) } ?: AppIcon.V) }
    Screen(T.settings.appIcon) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                AppIcon.entries.forEach { icon ->
                    row {
                        FormRowLayout(onClick = { if (icon != chosen) { icon.activate(context, app); chosen = icon } }) {
                            Box(Modifier.size(60.dp).clip(RoundedCornerShape(13.5.dp)).background(colorResource(icon.color)), Alignment.Center) {
                                // Launchers show the middle two thirds.
                                Image(painterResource(icon.drawing), null, Modifier.requiredSize(90.dp))
                            }
                            Text(icon.label(), Modifier.weight(1f))
                            if (icon == chosen) Symbol(R.drawable.ic_check, T.android.selected, tint = palette.link)
                        }
                    }
                }
            }
        }
    }
}

@get:DrawableRes
private val AppIcon.drawing get() = when (this) { AppIcon.V -> R.drawable.icon_v; AppIcon.FU -> R.drawable.icon_fu; AppIcon.FUKU -> R.drawable.icon_fuku }
@get:ColorRes
private val AppIcon.color get() = when (this) { AppIcon.V, AppIcon.FU -> R.color.start; AppIcon.FUKU -> R.color.icon_red }

/** The entry in the manifest that has this icon. */
private fun AppIcon.entry(context: Context) = ComponentName(context, "party.cleo.vendetta.app." + when (this) { AppIcon.V -> "IconV"; AppIcon.FU -> "IconFu"; AppIcon.FUKU -> "IconFuku" })

private fun AppIcon.isOn(context: Context) = when (context.packageManager.getComponentEnabledSetting(entry(context))) {
    PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
    PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> this == AppIcon.V
    else -> false
}

private fun AppIcon.activate(context: Context, app: AppModel) {
    // This one first, so that the launcher always has one to show.
    (listOf(this) + (AppIcon.entries - this)).forEach {
        val state = if (it == this) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
        context.packageManager.setComponentEnabledSetting(it.entry(context), state, PackageManager.DONT_KILL_APP)
    }
    // They belong to the entry that is gone.
    app.scope.launch { updateShortcuts(app) }
}
