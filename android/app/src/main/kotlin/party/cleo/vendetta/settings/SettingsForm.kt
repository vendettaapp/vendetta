package party.cleo.vendetta.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Slider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.browse.PagesScreen
import party.cleo.vendetta.core.FormControl
import party.cleo.vendetta.core.FormRow
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.SettingsLink
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.RowIcon
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.materialSymbol
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.library.CategoriesScreen
import party.cleo.vendetta.library.HiddenSeriesScreen
import party.cleo.vendetta.reader.HiddenPagesScreen
import party.cleo.vendetta.reader.ReaderButtonsScreen
import party.cleo.vendetta.series.GroupsScreen

/** `marked` is a row's id, and `mark` the colour that shows it. */
fun LazyListScope.form(model: FormModel, marked: String? = null, mark: Color = Color.Transparent) = model.sections.forEach { section ->
    group(section.title, section.footer) {
        section.rows.forEach { row ->
            row(hasIcon = row.symbol != null) { Box(if (row.id == marked) Modifier.background(mark) else Modifier) { SettingsRow(row, model.tracker) { model.change(row.id, it) } } }
        }
    }
}

@Composable
private fun SettingsRow(row: FormRow, tracker: Tracker, change: (FormValue) -> Unit) {
    val control = row.control
    if (control is FormControl.Choice && control.options.any { it.picture != null }) return Column(Modifier.graphicsLayer { alpha = if (row.enabled) 1f else 0.4f }) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            FormLine(Modifier.weight(1f)) {
                RowIcon(row.symbol?.let(::materialSymbol))
                Text(row.label)
            }
            OwnMenu(row, change)
        }
        PictureChoice(control.value, control.options, row.enabled) { change(FormValue.Text(it)) }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) { SettingsControl(row, tracker, change) }
        OwnMenu(row, change)
    }
}

/** For what a series has different from all others. */
@Composable
private fun OwnMenu(row: FormRow, change: (FormValue) -> Unit) {
    if (row.isOwn) Menu({ Item(T.settings.useTheSettingForAll, R.drawable.ic_undo) { change(FormValue.Usual) } }) { open -> IconAction(T.android.moreAbout(row.label), R.drawable.ic_more_horiz, onClick = open) }
}

@Composable
private fun SettingsControl(row: FormRow, tracker: Tracker, change: (FormValue) -> Unit) {
    val icon = row.symbol?.let(::materialSymbol)
    when (val control = row.control) {
        is FormControl.Switch -> SwitchRow(row.label, control.on, row.enabled, icon = icon) { change(FormValue.On(it)) }
        is FormControl.Choice -> ChoiceRow(row.label, control.value, control.options.map { it.value to it.label }, row.enabled, icon) { change(FormValue.Text(it)) }
        is FormControl.Slider -> Column(Modifier.padding(horizontal = 16.dp).padding(top = 12.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                RowIcon(icon)
                Text(row.label, Modifier.weight(1f))
                Text(control.text, style = Fonts.body.digits, color = palette.muted)
            }
            Slider(
                control.value.toFloat(), {
                    // The core counts from the smallest value in steps.
                    val value = control.min + ((it - control.min) / control.step).roundToInt() * control.step
                    if (value != control.value) change(FormValue.Number(value))
                }, Modifier.semantics {
                    contentDescription = row.label
                    stateDescription = control.text
                }, row.enabled, valueRange = control.min.toFloat()..control.max.toFloat(),
            )
        }
        is FormControl.Stepper -> FormLine(enabled = row.enabled) {
            Text(row.label, Modifier.weight(1f))
            IconAction(T.android.decrease, R.drawable.ic_remove, row.enabled && control.value > control.min) { change(FormValue.Number(control.value.toDouble() - 1)) }
            IconAction(T.android.increase, R.drawable.ic_add, row.enabled && control.value < control.max) { change(FormValue.Number(control.value.toDouble() + 1)) }
        }
        is FormControl.Color -> ColorRow(row.label, control.value) { change(FormValue.Text(it)) }
        is FormControl.Action -> {
            var asks by remember { mutableStateOf(false) }
            val question = control.question
            ButtonRow(row.label, icon, destructive = control.destructive, enabled = row.enabled) { if (question == null) change(FormValue.On(true)) else asks = true }
            if (asks && question != null) Confirm(question.title, question.message, question.button, control.destructive, { asks = false }) { change(FormValue.On(true)) }
        }
        is FormControl.Link -> {
            val perform = LocalPerform.current
            val library = app.library(tracker)
            LinkRow(row.label, icon = icon, detail = control.detail, enabled = row.enabled) {
                perform.open(Place.Own {
                    when (control.destination) {
                        SettingsLink.GENRE_COLORS -> GenreColorsScreen(tracker)
                        SettingsLink.HIDDEN_PAGES -> HiddenPagesScreen()
                        SettingsLink.READER_BUTTONS -> ReaderButtonsScreen()
                        SettingsLink.APP_ICON -> AppIconScreen()
                        SettingsLink.THEMES -> ThemesScreen(tracker)
                        SettingsLink.TABS -> TabBarScreen(tracker.id)
                        SettingsLink.PAGES -> PagesScreen(tracker)
                        SettingsLink.UNWANTED -> HiddenSeriesScreen(tracker)
                        SettingsLink.CATEGORIES -> if (library != null) CategoriesScreen(library)
                        SettingsLink.GROUPS -> GroupsScreen(tracker)
                    }
                })
            }
        }
    }
}

/** With a `row` that was searched for, the page opens there and marks it for a moment. `first` and `more` go above and below the core's own settings. */
@Composable
fun FormScreen(title: String, kind: FormKind, row: String?, first: LazyListScope.() -> Unit = {}, more: LazyListScope.() -> Unit = {}) {
    val model = rememberForm(kind)
    val list = rememberLazyListState()
    var isMarked by kept("marked") { mutableStateOf(row != null) }
    val mark by animateColorAsState(palette.primary.copy(alpha = if (isMarked) 0.25f else 0f), tween(600))
    LaunchedEffect(Unit) {
        if (row == null || !isMarked) return@LaunchedEffect
        list.scrollToItem(Counted().apply(first).items + model.position(row), -list.layoutInfo.viewportSize.height / 3)
        delay(1200)
        isMarked = false
    }
    Screen(title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            first()
            form(model, row, mark)
            more()
        }
    }
    ErrorDialog(model.error) { model.error = null }
}

/** Only how many there are. */
private class Counted : LazyListScope {
    var items = 0
        private set
    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) { items += 1 }
    override fun items(count: Int, key: ((Int) -> Any)?, contentType: (Int) -> Any?, itemContent: @Composable LazyItemScope.(Int) -> Unit) { items += count }
    override fun stickyHeader(key: Any?, contentType: Any?, content: @Composable LazyItemScope.(Int) -> Unit) { items += 1 }
}
