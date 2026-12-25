package party.cleo.vendetta.components

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.textParts
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LocalIsLoading
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

@Composable
fun ExpandableText(text: String, limit: Int = 5, modifier: Modifier = Modifier.padding(horizontal = Sizes.margin)) {
    var isExpanded by remember(text) { mutableStateOf(false) }
    var isCut by remember(text) { mutableStateOf(false) }
    /** What would give something away. */
    var isTold by remember(text) { mutableStateOf(false) }
    val link = palette.link
    val cover = palette.muted
    val hides = "||" in text && !isTold
    val isLoading = LocalIsLoading.current
    Column(modifier.fillMaxWidth().animateContentSize(), Arrangement.spacedBy(6.dp)) {
        Text(
            remember(text, link, cover, isTold) { styled(text, link, cover, isTold) { isTold = true } },
            if (!hides) Modifier else Modifier.semantics {
                contentDescription = hidden(text)
                onClick(T.android.showTheSpoiler) {
                    isTold = true
                    true
                }
            },
            style = Fonts.subheadline.copy(lineHeight = 23.sp),
            maxLines = if (isExpanded) Int.MAX_VALUE else limit, overflow = TextOverflow.Ellipsis,
            onTextLayout = { if (!isExpanded && !isLoading) isCut = it.hasVisualOverflow },
        )
        if (isCut) {
            Text(
                if (isExpanded) T.series.showLess else T.series.showMore, Modifier.clickable { isExpanded = !isExpanded }.padding(vertical = 4.dp),
                style = Fonts.subheadline.semibold, color = palette.link,
            )
        }
    }
}

/** All of it, with its links. */
fun linked(text: String, link: Color) = markdown(text, link)

/** With what would give something away as a word that says so, for where there is no room to show it. */
private fun withoutSpoilers(text: String) = if ("||" in text) textParts(text).joinToString("") { if (it.isSpoiler) T.series.spoiler else it.text } else text

/** Only the words. */
fun hidden(text: String) = markdown(withoutSpoilers(text), null).text

/** For a few lines on something that opens: with what is bold or slanted, but without links. */
fun short(text: String) = markdown(withoutSpoilers(text), null)

// parity: page.spoilers
private fun styled(text: String, link: Color, cover: Color, isTold: Boolean, tell: () -> Unit): AnnotatedString {
    if ("||" !in text) return markdown(text, link)
    return buildAnnotatedString {
        textParts(text).forEach { part ->
            val words = markdown(part.text, link)
            if (!part.isSpoiler) append(words)
            else if (isTold) withStyle(SpanStyle(background = cover.copy(alpha = 0.15f))) { append(words) }
            // Without its links, and in one colour with what is behind it.
            else withLink(LinkAnnotation.Clickable("spoiler", TextLinkStyles(SpanStyle(color = Color.Transparent, background = cover))) { tell() }) { append(words.text) }
        }
    }
}

private const val INSIDE = """(?!\s)(?:\\.|[^\\\n])+?"""
private val escaped = Regex("""\\([\\*_\[\]()~`>#+\-.!|{}])""")
private val marks = Regex("""${escaped.pattern}|\*\*($INSIDE)\*\*|__($INSIDE)__|\*($INSIDE)\*|\b_($INSIDE)_\b|\[((?:\\.|[^\]\\])+)]\((https?://[^)\s]+)\)""")

/** Bold, italic and links, which is what descriptions use. */
private fun markdown(text: String, /** Null leaves out where links go. */ link: Color?): AnnotatedString = buildAnnotatedString {
    fun add(part: String) {
        var from = 0
        marks.findAll(part).forEach { found ->
            append(part.substring(from, found.range.first))
            val (plain, bold, otherBold, italic, otherItalic, label, address) = found.destructured
            when {
                // A sign that would mean something without the backslash.
                plain.isNotEmpty() -> append(plain)
                address.isNotEmpty() -> if (link == null) add(label) else withLink(LinkAnnotation.Url(address, TextLinkStyles(SpanStyle(link)))) { append(label.replace(escaped, "$1")) }
                (bold + otherBold).isNotEmpty() -> withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { add(bold + otherBold) }
                else -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { add(italic + otherItalic) }
            }
            from = found.range.last + 1
        }
        append(part.substring(from))
    }
    add(text)
}
