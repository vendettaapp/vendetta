package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Chip
import party.cleo.vendetta.core.HeaderLook
import party.cleo.vendetta.core.HeaderSet
import party.cleo.vendetta.design.Block
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LocalPullOffset
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.PlaceholderGroup
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.barHeight
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.raised

/** What stands below the header until a series is there: its numbers, the button to track it, tabs and a text. */
@Composable
fun SeriesPlaceholder(/** Whether the last page of this tracker had them above its tabs. Nothing before the first one. */ hasNumbers: Boolean?, hasButton: Boolean) = PlaceholderGroup(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) {
    Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
        // With facts next to the cover, most trackers have none.
        if (hasNumbers ?: (palette.style.header != HeaderLook.FACTS)) Row(horizontalArrangement = Arrangement.spacedBy(Sizes.gap)) { repeat(4) { Block(36.dp, Modifier.weight(1f)) } }
        if (hasButton) Box(Modifier.fillMaxWidth().height(48.dp).background(palette.fill, palette.control))
        Block(36.dp)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            repeat(5) { Block(13.dp) }
            Block(13.dp, Modifier.width(180.dp))
        }
    }
}

/** The cover of the series on this screen where the user came from, which is here already. */
val LocalPreviewCover = staticCompositionLocalOf<String?> { null }

// parity: series.header
@Composable
fun SeriesHeader(header: HeaderSet) {
    var showsTitles by remember { mutableStateOf(false) }
    val openTitles = { showsTitles = true }
    when (palette.style.header) {
        HeaderLook.BESIDE -> HeaderSideBySide(header, openTitles)
        HeaderLook.FACTS -> HeaderWithFacts(header, openTitles)
        HeaderLook.CENTERED -> HeaderCentered(header, openTitles)
        HeaderLook.ART -> HeaderWithArt(header, openTitles)
        // Large text finds no room next to the cover.
        HeaderLook.OVERLAP -> if (palette.isOnImage) HeaderOverlapping(header, openTitles) else HeaderSideBySide(header, openTitles)
    }
    if (showsTitles) AlternativeTitlesSheet(header.titles) { showsTitles = false }
}

@Composable
private fun HeaderSideBySide(header: HeaderSet, openTitles: () -> Unit) {
    val words: @Composable (TextStyle, Int, Boolean) -> Unit = { style, lines, showsOther ->
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            HeaderBadges(header)
            if (showsOther) {
                HeaderName(header, style, openTitles, lines)
                OtherName(header, openTitles)
            } else Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f, fill = false)) { HeaderName(header, style, openTitles, lines) }
                if (header.names > 1) Symbol(R.drawable.ic_expand_more, size = 18.dp, tint = palette.muted)
            }
            HeaderLines(header)
        }
    }
    val modifier = Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)
    // Side by side leaves too little room for very large text.
    if (LocalDensity.current.fontScale > 1.5f) {
        Column(modifier, Arrangement.spacedBy(16.dp)) {
            HeaderCover(header, 128.dp)
            words(Fonts.title2, 4, true)
        }
    } else {
        Row(modifier, Arrangement.spacedBy(16.dp), Alignment.Bottom) {
            HeaderCover(header, 128.dp)
            // Never taller than the cover: without the other name when the title needs its place, and then with a smaller title.
            FirstFittingHeight(
                128.dp / palette.coverAspect, Modifier.weight(1f),
                { words(Fonts.title2, Int.MAX_VALUE, true) }, { words(Fonts.title2, Int.MAX_VALUE, false) }, { words(Fonts.title3, Int.MAX_VALUE, false) },
                { words(Fonts.headline, Int.MAX_VALUE, false) }, { words(Fonts.headline, 4, false) },
            )
        }
    }
}

/** Shows the first of [choices] that isn't taller than [height], or the last one. */
@Composable
private fun FirstFittingHeight(height: Dp, modifier: Modifier, vararg choices: @Composable () -> Unit) = SubcomposeLayout(modifier) { room ->
    val free = room.copy(minHeight = 0, maxHeight = Constraints.Infinity)
    for ((index, choice) in choices.withIndex()) {
        val made = subcompose(index, choice).map { it.measure(free) }
        val tallest = made.maxOf { it.height }
        if (tallest <= height.roundToPx() || index == choices.lastIndex) return@SubcomposeLayout layout(made.maxOf { it.width }, tallest) { made.forEach { it.place(0, 0) } }
    }
    layout(0, 0) {}
}

@Composable
private fun HeaderWithFacts(header: HeaderSet, openTitles: () -> Unit) = Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(14.dp)) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        HeaderName(header, Fonts.title2, openTitles)
        OtherName(header, openTitles)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        HeaderCover(header, if (LocalDensity.current.fontScale > 1.5f) 96.dp else 140.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(12.dp)) {
            if (header.facts.isEmpty()) {
                HeaderBadges(header)
                HeaderLines(header)
            } else listOf(header.facts, header.people.map(::withEditIcon)).filter { it.isNotEmpty() }.forEach { chips ->
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { chips.forEach { ChipView(it, isSmall = true) } }
            }
        }
    }
}

/** Among so many facts, it shows that this is a person. */
private fun withEditIcon(person: Chip) = person.copy(icon = person.icon ?: "pencil")

@Composable
private fun HeaderCentered(header: HeaderSet, openTitles: () -> Unit) = Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
    HeaderCover(header, 156.dp)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        HeaderName(header, Fonts.title2.copy(textAlign = TextAlign.Center), openTitles)
        OtherName(header, openTitles)
        HeaderBadges(header)
        HeaderDetails(header, TextAlign.Center)
    }
}

/** Not where the header takes only a part of the width, as the bar above is one for all of it. */
val LocalIsBehindBar = staticCompositionLocalOf { true }

/** The picture at the top of a page. It starts behind the bar, and grows when the page is pulled down, so that there is never a gap above it. */
@Composable
private fun HeaderImage(/** Below the bar. */ height: Dp, content: @Composable BoxScope.() -> Unit) {
    val bar = if (LocalIsBehindBar.current) barHeight else 0.dp
    val pulled = LocalPullOffset.current
    Box(Modifier.layout { picture, room ->
        val above = bar.roundToPx()
        val placed = picture.measure(Constraints.fixed(room.maxWidth, height.roundToPx() + above))
        layout(placed.width, height.roundToPx()) {
            placed.placeWithLayer(0, -above) {
                scaleX = (placed.height + pulled()) / placed.height
                scaleY = scaleX
                transformOrigin = TransformOrigin(0.5f, 1f)
            }
        }
    }, content = content)
}

/** Starts behind the bar at the top, where the picture is. */
@Composable
private fun HeaderWithArt(header: HeaderSet, openTitles: () -> Unit) {
    val background = palette.background
    val showCovers = LocalShowCovers.current
    Box(Modifier.fillMaxWidth(), Alignment.BottomStart) {
        Box(if (showCovers == null) Modifier else Modifier.pressable(onClick = showCovers).semantics { contentDescription = T.series.covers }) {
            HeaderImage(340.dp) {
                RemoteImage(header.art ?: header.cover, Modifier.fillMaxSize(), meanwhile = LocalPreviewCover.current)
                // The buttons and the clock stand on any picture, without glass of their own.
                Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to background.copy(alpha = 0.7f), 0.12f to background.copy(alpha = 0.55f), 0.28f to background.copy(alpha = 0f), 0.35f to background.copy(alpha = 0f), 0.65f to background.copy(alpha = 0.8f), 1f to background)))
            }
        }
        Column(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(6.dp)) {
            HeaderBadges(header)
            HeaderName(header, Fonts.largeTitle, openTitles)
            OtherName(header, openTitles)
            HeaderDetails(header, TextAlign.Start)
        }
    }
}

/** Whether the top of a series is a picture with words on it, up to behind the bar. */
val Palette.isOnImage @Composable get() = style.header == HeaderLook.OVERLAP && LocalDensity.current.fontScale <= 1.5f

/** The picture goes up behind the bar, and the cover stands over its lower edge. What is on it is white in every theme. Series without a picture have their cover there, blurred. */
@Composable
private fun HeaderOverlapping(header: HeaderSet, openTitles: () -> Unit) = Box(Modifier.fillMaxWidth()) {
    val showCovers = LocalShowCovers.current
    val height = 208.dp
    val words = 108.dp
    HeaderImage(height) {
        RemoteImage(header.cover, Modifier.fillMaxSize(), pixels = 60, isBlurred = true, meanwhile = LocalPreviewCover.current)
        // Fades in over it.
        header.art?.let { RemoteImage(it, Modifier.fillMaxSize(), isClear = true) }
        // Darker again behind the bar, whose white buttons have no glass of their own.
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color.Black.copy(alpha = 0.55f), 0.45f to Color.Black.copy(alpha = 0.35f), 1f to Color.Black.copy(alpha = 0.65f))))
    }
    Row(Modifier.padding(horizontal = Sizes.margin).padding(top = height - words), Arrangement.spacedBy(14.dp)) {
        val edge = 2.dp
        Cover(
            header.cover, 112.dp,
            Modifier.background(palette.background, RoundedCornerShape(palette.cornerRadius + edge)).padding(edge).then(if (showCovers == null) Modifier else Modifier.pressable(onClick = showCovers).semantics { contentDescription = T.series.covers }),
            placeholder = LocalPreviewCover.current,
        )
        Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
            // It grows upwards when the title is long.
            Box(Modifier.fillMaxWidth().height(words).wrapContentHeight(Alignment.Bottom, unbounded = true).padding(bottom = 10.dp)) {
                val shadow = Shadow(Color.Black.copy(alpha = 0.5f), blurRadius = 12f)
                val quiet = Color.White.copy(alpha = 0.85f)
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    // The creators stand below, by themselves.
                    val details = header.details.filter { line -> header.people.none { it.text in line } }
                    if (details.isNotEmpty()) Text(details.joinToString(" · "), style = Fonts.footnote.copy(fontWeight = FontWeight.Medium, shadow = shadow), color = quiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    HeaderName(header, Fonts.title2.copy(shadow = shadow), openTitles, lines = 3, color = Color.White, shrinks = true)
                    OtherName(header, openTitles, quiet, lines = 1)
                }
            }
            HeaderBadges(header)
            if (header.people.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { header.people.forEach { ChipView(it, isSmall = true) } }
        }
    }
}

@Composable
private fun HeaderCover(header: HeaderSet, width: Dp) {
    val showCovers = LocalShowCovers.current
    Cover(
        header.cover, width,
        Modifier.raised(12.dp, RoundedCornerShape(palette.cornerRadius)).then(if (showCovers == null) Modifier else Modifier.pressable(onClick = showCovers).semantics { contentDescription = T.series.covers }),
        placeholder = LocalPreviewCover.current,
    )
}

@Composable
private fun HeaderBadges(header: HeaderSet) {
    if (header.badges.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { header.badges.forEach { BadgeView(it) } }
}

@Composable
private fun HeaderLines(header: HeaderSet) = header.details.forEach { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }

@Composable
private fun HeaderDetails(header: HeaderSet, align: TextAlign) {
    if (header.details.isNotEmpty()) Text(header.details.joinToString(" · "), style = Fonts.footnote, color = palette.muted, textAlign = align, maxLines = 2, overflow = TextOverflow.Ellipsis)
}
