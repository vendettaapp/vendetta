package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.Route
import party.cleo.vendetta.app.Stack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.core.ReaderScope
import party.cleo.vendetta.core.ReaderSettingsPage
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.settings.FadingForSlider
import party.cleo.vendetta.settings.FormKind
import party.cleo.vendetta.settings.LocalCropByHand
import party.cleo.vendetta.settings.LocalSliderPreview
import party.cleo.vendetta.settings.SliderPreview
import party.cleo.vendetta.settings.form
import party.cleo.vendetta.settings.rememberForm

/** The settings sheet of the reader. Changes are visible behind it at once. */
// parity: reader.series-settings, reader.kind-settings
@Composable
fun ReaderSettingsSheet(model: ReaderModel, onClosed: () -> Unit) {
    val preview = remember { SliderPreview() }
    val opacity by preview.opacity()
    Sheet(onClosed, isHalf = true, opacity = { opacity }) { close ->
        val routes = remember { mutableStateListOf(Route(Place.Own { SettingsList(model, close) })) }
        val cropByHand: () -> Unit = remember {
            {
                close()
                model.app.scope.launch { failure { model.startSeriesCrop() }?.tell() }
            }
        }
        CompositionLocalProvider(LocalSliderPreview provides preview, LocalCropByHand provides cropByHand) {
            FadingForSlider(preview, { opacity }) { Stack(routes, close) { place -> (place as? Place.Own)?.content() } }
        }
    }
}

@Composable
private fun SettingsList(model: ReaderModel, close: () -> Unit) = Column {
    var showsAll by rememberChoice("reader settings of all")
    var showsKind by rememberChoice("reader settings of kind")
    // Selects the tab whose settings apply to this series.
    remember {
        val scope = model.logErrors { model.app.core.customReaderScope(model.scope) }
        if (scope != null) {
            showsAll = false
            showsKind = scope is ReaderScope.Kind
        }
    }
    val allForm = FormKind.Reader(ReaderScope.All, model.mode, ReaderSettingsPage.QUICK, model.scope)
    val kindForm = model.seriesKind?.let { FormKind.Reader(ReaderScope.Kind(it), model.mode, ReaderSettingsPage.QUICK, model.scope) to Texts.observed(it.label()) }
    val seriesForm = FormKind.Reader(model.scope, model.defaultMode, ReaderSettingsPage.QUICK, model.scope)
    val selectedForm = if (showsAll) allForm else kindForm?.first?.takeIf { showsKind } ?: seriesForm
    val form = rememberForm(selectedForm)
    SheetBar(T.reader.reader, trailing = { BarTextButton(T.common.done, onClick = close) })
    Segments(listOfNotNull(allForm to T.reader.allSeries, kindForm, seriesForm to T.reader.thisSeries), selectedForm, Modifier.padding(horizontal = Sizes.margin)) {
        showsAll = it == allForm
        showsKind = it == kindForm?.first
    }
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) { form(form) }
    ErrorDialog(form.error) { form.error = null }
}
