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
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.named
import party.cleo.vendetta.design.orBlack
import party.cleo.vendetta.design.pressable

/** The logos of the sources a series is read with, or the way to link one. */
// parity: series.source-button
@Composable
fun SourcesButton(model: SourceLinks, tracker: String, info: SeriesInfo) {
    val links = model.all
    val current = links.firstOrNull()
    val perform = LocalActionHandler.current
    val link: () -> Unit = { perform.open(Place.Own { LinkSourceScreen(tracker, info.id, listOf(info.title) + info.altTitles, model::link) }) }
    if (current == null) return BarIconButton(T.linking.linkSource, R.drawable.ic_link, onClick = link)
    val app = app
    val icons by produceState(emptyMap<Pair<SourceBackend, String>, String?>(), links) {
        // Without them there are still the initials.
        for (place in links.map { it.backend }.distinct()) failure { value = value + app.runInBackground { readingSources(place) }.associate { (place to it.id) to it.icon } }
    }
    Menu({
        Title(T.linking.readWith)
        links.forEach { Item(it.sourceName, detail = it.title, checked = it == current) { model.link(it) } }
        Gap()
        Item(T.linking.linkAnotherSource, R.drawable.ic_add, onClick = link)
        Submenu(T.linking.unlink, R.drawable.ic_do_not_disturb_on) { links.forEach { Item(it.sourceName, destructive = true) { model.unlink(it) } } }
    }) { open ->
        Box(Modifier.size(48.dp + LOGO_OFFSET * (minOf(links.size, 3) - 1), 48.dp).pressable(onClick = open).named(T.linking.readsWith(Texts.list(links.map { it.sourceName }))), Alignment.Center) {
            Logos(links.take(3).map { it to icons[it.backend to it.source] })
        }
    }
}

private val LOGO_SIZE = 28.dp
private val LOGO_OFFSET = 19.dp

/** Circles that overlap, each with a gap cut into the one behind it. */
@Composable
private fun Logos(logos: List<Pair<SourceLink, String?>>) = Box(Modifier.size(LOGO_SIZE + LOGO_OFFSET * (logos.size - 1), LOGO_SIZE)) {
    logos.forEachIndexed { index, (link, icon) ->
        val isOwn = link.backend == SourceBackend.LOCAL_FILES
        Box(
            Modifier.offset(LOGO_OFFSET * index).size(LOGO_SIZE).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
                drawContent()
                if (index > 0) drawCircle(Color.Black, LOGO_SIZE.toPx() / 2 + 2.dp.toPx(), Offset(LOGO_SIZE.toPx() / 2 - LOGO_OFFSET.toPx(), LOGO_SIZE.toPx() / 2), blendMode = BlendMode.DstOut)
            }.clip(CircleShape).background((if (isOwn) Tile.files.color else Color.Gray).orBlack()),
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
