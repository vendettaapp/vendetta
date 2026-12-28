package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.SettingChangeEffect
import party.cleo.vendetta.core.ThemeVariant
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.exportTheme
import party.cleo.vendetta.core.themeColor
import party.cleo.vendetta.core.themeContrastWarning
import party.cleo.vendetta.core.themeIllustration
import party.cleo.vendetta.core.themeParts
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group

@Composable
fun ThemeEditor(original: ThemeVariant, tracker: Tracker) {
    val app = app
    val context = LocalContext.current
    val back = LocalBack.current
    var theme by kept("theme") { mutableStateOf(original) }
    var isRemoving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val isNew = original.id.isEmpty()
    Screen(if (isNew) T.theme.newTheme else T.theme.editTheme, actions = {
        BarTextButton(T.common.save) {
            try {
                val id = app.core.saveTheme(theme)
                if (isNew) app.core.changeSetting("theme", FormValue.Text(id), tracker.id)
                app.applySettingChange(SettingChangeEffect.TRACKERS)
                AppSettings.reload()
                back()
            } catch (e: CoreException) { error = e }
        }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            item { Box(Modifier.fillMaxWidth().padding(top = 12.dp), Alignment.Center) { IllustrationView(themeIllustration(theme), 220.dp) } }
            group(footer = T.android.darkThemesGetLightBars) {
                row {
                    FormRowLayout {
                        Text(T.theme.name, Modifier.weight(1f))
                        Field(theme.name, { theme = theme.copy(name = it.take(40)) }, T.theme.myTheme, Modifier.weight(2f), style = Fonts.body.copy(textAlign = TextAlign.End), height = 36.dp)
                    }
                }
                row { SwitchRow(T.theme.dark, theme.dark) { theme = theme.copy(dark = it) } }
            }
            group(T.theme.colors, themeContrastWarning(theme)) {
                themeParts().forEach { part ->
                    row { ColorRow(part.label, themeColor(theme, part.id)) { theme = theme.copy(colors = theme.colors + (part.id to it)) } }
                }
            }
            group {
                row { ButtonRow(T.theme.shareTheme, R.drawable.ic_share) { Browser.share(context, exportTheme(theme)) } }
                if (!isNew) row { ButtonRow(T.common.delete, R.drawable.ic_delete, destructive = true) { isRemoving = true } }
            }
        }
    }
    if (isRemoving) RemoveTheme(original, back) { isRemoving = false }
    ErrorDialog(error) { error = null }
}
