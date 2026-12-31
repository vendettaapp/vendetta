package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.core.Flow
import party.cleo.vendetta.core.PeopleSet
import party.cleo.vendetta.core.Person
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** Characters, authors and people whom the user follows. */
// parity: page.people, series.friends
fun LazyListScope.people(set: PeopleSet, id: String, look: ListStyle) = when (set.layout) {
    Flow.RAIL -> item(id, "people") { ComponentContent(look) { Rail { itemsIndexed(set.items) { _, person -> PersonCard(person, Modifier.width(96.dp)) } } } }
    Flow.GRID -> tiles(set.items, id, look, 96.dp, 16.dp) { PersonCard(it) }
}

@Composable
private fun PersonCard(person: Person, modifier: Modifier = Modifier) = ActionLink(person.action, modifier.semantics(mergeDescendants = true) {}) {
    val isRound = palette.style.hasRoundFaces
    val (side, words) = if (isRound) Alignment.CenterHorizontally to TextAlign.Center else Alignment.Start to TextAlign.Start
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), side) {
        // Faces are at the top of portraits.
        RemoteImage(
            person.image, Modifier.fillMaxWidth().aspectRatio(if (isRound) 1f else 96f / 108).clip(if (isRound) CircleShape else RoundedCornerShape(palette.cornerRadius)),
            icon = R.drawable.ic_person_fill, alignment = Alignment.TopCenter,
        )
        Column(verticalArrangement = Arrangement.spacedBy(1.dp), horizontalAlignment = side) {
            Text(person.name, style = Fonts.footnote.semibold, textAlign = words, maxLines = 2, overflow = TextOverflow.Ellipsis)
            listOfNotNull(person.detail, person.note).forEach { Text(it, style = Fonts.caption, color = palette.muted, textAlign = words, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
    }
}
