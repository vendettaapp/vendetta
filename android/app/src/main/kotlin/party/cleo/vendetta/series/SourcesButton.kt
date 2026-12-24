package party.cleo.vendetta.series

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.pressable

/** The logos of the sources a series is read with, or the way to link one. */
// parity: series.source-button
@Composable
fun SourcesButton(model: SourceLinks, info: SeriesInfo) {
    val links = model.all
    val current = links.firstOrNull()
    val perform = LocalPerform.current
    val link: () -> Unit = { perform.open(Place.Own { LinkSourceScreen(info, model::link) }) }
    if (current == null) return IconAction(T.linking.linkSource, R.drawable.ic_link, onClick = link)
    val app = app
    val icons by produceState(emptyMap<Pair<SourcePlace, String>, String?>(), links) {
        // Without them there are still the initials.
        for (place in links.map { it.place }.distinct()) failure { value = value + app.ask { readingSources(place) }.associate { (place to it.id) to it.icon } }
    }
    Menu({
        Title(T.linking.readWith)
        links.forEach { Item(it.sourceName, detail = it.title, checked = it == current) { model.link(it) } }
        Gap()
        Item(T.linking.linkAnotherSource, R.drawable.ic_add, onClick = link)
        Submenu(T.linking.unlink, R.drawable.ic_do_not_disturb_on) { links.forEach { Item(it.sourceName, destructive = true) { model.unlink(it) } } }
    }) { open ->
        Box(Modifier.size(48.dp + STEP * (minOf(links.size, 3) - 1), 48.dp).pressable(onClick = open).semantics { contentDescription = T.linking.readsWith(links.joinToString { it.sourceName }) }, Alignment.Center) {
            Logos(links.take(3).map { it to icons[it.place to it.source] })
        }
    }
}

private val LOGO = 28.dp
private val STEP = 19.dp

/** Circles that overlap, each with a gap cut into the one behind it. */
@Composable
private fun Logos(logos: List<Pair<SourceLink, String?>>) = Box(Modifier.size(LOGO + STEP * (logos.size - 1), LOGO)) {
    logos.forEachIndexed { index, (link, icon) ->
        val isOwn = link.place == SourcePlace.FILES
        Box(
            Modifier.offset(STEP * index).size(LOGO).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
                drawContent()
                if (index > 0) drawCircle(Color.Black, LOGO.toPx() / 2 + 2.dp.toPx(), Offset(LOGO.toPx() / 2 - STEP.toPx(), LOGO.toPx() / 2), blendMode = BlendMode.DstOut)
            }.clip(CircleShape).background(if (isOwn) Tile.files.color else Color.Gray),
            Alignment.Center,
        ) {
            when {
                isOwn -> Symbol(Tile.files.icon, size = 14.dp, tint = Color.White)
                icon != null -> RemoteImage(icon, Modifier.fillMaxSize())
                else -> Text(link.sourceName.take(1), style = Fonts.footnote.bold, color = Color.White)
            }
        }
    }
}
