package party.cleo.vendetta.settings

import android.content.ClipboardManager
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SettingChangeEffect
import party.cleo.vendetta.core.ThemeVariant
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.exportTheme
import party.cleo.vendetta.core.parseTheme
import party.cleo.vendetta.core.themeIllustration
import party.cleo.vendetta.core.themeTemplates
import party.cleo.vendetta.core.usesTheme
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelAndValue
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable

/** Themes that the user made. */
// parity: app.own-themes
@Composable
fun ThemesScreen(tracker: Tracker) {
    val app = app
    val context = LocalContext.current
    val perform = LocalActionHandler.current
    var error by remember { mutableStateOf<CoreException?>(null) }
    var removing by remember { mutableStateOf<ThemeVariant?>(null) }
    val startsDark = isSystemInDarkTheme()
    var isDark by rememberSaveable { mutableStateOf(startsDark) }
    val own = remember(AppSettings.revision) { app.core.logErrors { customThemes() }.orEmpty() }
    val edit = { theme: ThemeVariant -> perform.open(Place.Own { ThemeEditor(theme, tracker) }) }
    Screen(T.theme.yourThemes) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (own.isNotEmpty()) group {
                own.forEach { theme ->
                    row {
                        LongPressMenu(menu = {
                            Item(T.theme.shareTheme, R.drawable.ic_share) { Browser.share(context, exportTheme(theme)) }
                            Item(T.common.delete, R.drawable.ic_delete, destructive = true) { removing = theme }
                        }) { hold ->
                            FormRowLayout(onHold = hold, onClick = { edit(theme) }) {
                                IllustrationView(themeIllustration(theme), 64.dp)
                                LabelAndValue(theme.name, if (app.trackers.any { it.id == tracker.id && usesTheme(it, theme.id) }) T.theme.inUse else "", Modifier.weight(1f), style = Fonts.subheadline)
                                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                            }
                        }
                    }
                }
            }
            group(T.theme.templates) {
                row {
                    Segments(listOf(false to T.everything.light, true to T.everything.dark), isDark, Modifier.padding(horizontal = 16.dp).padding(top = 14.dp)) { isDark = it }
                    ThemeTemplates(tracker, isDark, edit)
                }
            }
            group(footer = T.theme.theyCanBeChosenFor) {
                row {
                    ButtonRow(T.theme.pasteATheme, R.drawable.ic_content_paste) {
                        val text = context.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.coerceToText(context)
                        try { edit(parseTheme(text?.toString().orEmpty())) } catch (e: CoreException) { error = e }
                    }
                }
            }
        }
    }
    removing?.let { theme -> RemoveTheme(theme) { removing = null } }
    ErrorDialog(error) { error = null }
}

/** What the tracker looks like, and well-known color schemes. */
@Composable
private fun ThemeTemplates(tracker: Tracker, isDark: Boolean, pick: (ThemeVariant) -> Unit) {
    val own = tracker.theme.variants.filter { it.dark == isDark && !it.id.startsWith("own:") }
    val all = remember(own, isDark) { own + themeTemplates(isDark) }
    Column(Modifier.padding(horizontal = 8.dp, vertical = 10.dp)) {
        all.chunked(3).forEach { line ->
            Row {
                line.forEach { theme ->
                    Column(
                        Modifier.weight(1f).clip(RoundedCornerShape(12.dp)).pressable { pick(if (theme.id.isEmpty()) theme else theme.copy(id = "", name = T.theme.myTheme)) }.padding(vertical = 9.dp, horizontal = 4.dp),
                        Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally,
                    ) {
                        IllustrationView(themeIllustration(theme), 130.dp)
                        Text(theme.name, style = Fonts.caption, textAlign = TextAlign.Center, maxLines = 2)
                    }
                }
                repeat(3 - line.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
fun RemoveTheme(theme: ThemeVariant, onRemoved: () -> Unit = {}, onClosed: () -> Unit) {
    val app = app
    ConfirmDialog(T.theme.deleteTheme(theme.name), T.theme.trackersGoBack, T.common.delete, onClosed = onClosed) {
        app.core.showErrors { removeTheme(theme.id) }
        app.applySettingChange(SettingChangeEffect.TRACKERS)
        AppSettings.reload()
        onRemoved()
    }
}
