package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.inpaintingModel
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Turns inpainting on and off. Turning it on downloads the model. */
// parity: reader.repaint
@Composable
fun InpaintingScreen() {
    Screen(T.settings.repaintDrawings) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = "${T.reader.logosOverDrawingsGo}\n\n${T.reader.itLoadsAFile(size = Texts.size(inpaintingModel().size.toLong()))}") {
                row { SwitchRow(T.settings.repaintDrawings, Inpainting.state != Inpainting.State.Off, change = Inpainting::setEnabled) }
                (Inpainting.state as? Inpainting.State.Loading)?.let { loading ->
                    row { FormRowLayout { LinearProgressIndicator({ loading.progress }, Modifier.fillMaxWidth(), palette.primary, palette.fill, gapSize = 0.dp, drawStopIndicator = {}) } }
                }
            }
        }
    }
}
