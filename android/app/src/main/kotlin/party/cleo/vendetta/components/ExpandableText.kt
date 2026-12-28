package party.cleo.vendetta.components

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.view.textclassifier.TextClassificationManager
import android.view.textclassifier.TextLanguage
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.splitSpoilers
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LocalIsLoading
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.readable
import party.cleo.vendetta.design.semibold

@Composable
fun ExpandableText(text: String, limit: Int = 5, modifier: Modifier = Modifier.padding(horizontal = Sizes.margin)) {
    var isExpanded by remember(text) { mutableStateOf(false) }
    var isCut by remember(text) { mutableStateOf(false) }
    /** What would give something away. */
    var isRevealed by remember(text) { mutableStateOf(false) }
    val link = palette.link
    val cover = palette.muted
    val hides = "||" in text && !isRevealed
    val isLoading = LocalIsLoading.current
    Column(modifier.readable().fillMaxWidth().animateContentSize(), Arrangement.spacedBy(6.dp)) {
        Text(
            remember(text, link, cover, isRevealed) { styled(text, link, cover, isRevealed) { isRevealed = true } },
            if (!hides) Modifier else Modifier.semantics {
                contentDescription = withHiddenSpoilers(text)
                onClick(T.android.showTheSpoiler) {
                    isRevealed = true
                    true
                }
            },
            style = Fonts.subheadline.copy(lineHeight = 23.sp),
            maxLines = if (isExpanded) Int.MAX_VALUE else limit, overflow = TextOverflow.Ellipsis,
            onTextLayout = { if (!isExpanded && !isLoading) isCut = it.hasVisualOverflow },
        )
        val translation = if (isLoading) null else rememberTranslation(text, isRevealed)
        if (isCut || translation != null) Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
            if (isCut) TextLink(if (isExpanded) T.series.showLess else T.series.showMore) { isExpanded = !isExpanded }
            translation?.let { TextLink(T.series.translate, it) }
        }
    }
}

@Composable
private fun TextLink(title: String, action: () -> Unit) =
    Text(title, Modifier.clickable(role = Role.Button, onClick = action).padding(vertical = 4.dp), style = Fonts.subheadline.semibold, color = palette.link)

/** Hands the text to the translation app of the device. Null without one, and for texts in one of the languages of the device. */
// parity: page.translate
@Composable
private fun rememberTranslation(text: String, isRevealed: Boolean): (() -> Unit)? {
    val context = LocalContext.current
    val isForeign by produceState(false, text) { value = withContext(Dispatchers.Default) { canTranslate(context, withHiddenSpoilers(text)) } }
    if (!isForeign) return null
    return {
        val words = if (isRevealed) markdown(splitSpoilers(text).joinToString("") { it.text }, null).text else withHiddenSpoilers(text)
        try { context.startActivity(translateIntent.putExtra(Intent.EXTRA_TEXT, words)) } catch (_: ActivityNotFoundException) { Logbook.add(LogLevel.WARNING, LogArea.APP, "No app on the device translates") }
    }
}

private val translateIntent get() = Intent(Intent.ACTION_TRANSLATE)

/** Whether a text is clearly in a language that isn't among those of the device, and something can translate it. */
private fun canTranslate(context: Context, text: String): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || text.length < 20) return false
    if (context.packageManager.resolveActivity(translateIntent, 0) == null) return false
    val found = context.getSystemService(TextClassificationManager::class.java).textClassifier.detectLanguage(TextLanguage.Request.Builder(text).build())
    if (found.localeHypothesisCount == 0) return false
    val language = found.getLocale(0)
    val own = context.resources.configuration.locales
    return found.getConfidenceScore(language) > 0.8f && (0 until own.size()).none { own[it].language == language.language }
}

/** All of it, with its links. */
fun linked(text: String, link: Color) = markdown(text, link)

/** With what would give something away as a word that says so, for where there is no room to show it. */
private fun withoutSpoilers(text: String) = if ("||" in text) splitSpoilers(text).joinToString("") { if (it.isSpoiler) T.series.spoiler else it.text } else text

/** Only the words. */
fun withHiddenSpoilers(text: String) = markdown(withoutSpoilers(text), null).text

/** For a few lines on something that opens: with what is bold or slanted, but without links. */
fun short(text: String) = markdown(withoutSpoilers(text), null)

// parity: page.spoilers
private fun styled(text: String, link: Color, cover: Color, isRevealed: Boolean, reveal: () -> Unit): AnnotatedString {
    if ("||" !in text) return markdown(text, link)
    return buildAnnotatedString {
        splitSpoilers(text).forEach { part ->
            val words = markdown(part.text, link)
            if (!part.isSpoiler) append(words)
            else if (isRevealed) withStyle(SpanStyle(background = cover.faded(0.15f))) { append(words) }
            // Without its links, and in one color with what is behind it.
            else withLink(LinkAnnotation.Clickable("spoiler", TextLinkStyles(SpanStyle(color = Color.Transparent, background = cover))) { reveal() }) { append(words.text) }
        }
    }
}

private const val EMPHASIZED_TEXT = """(?!\s)(?:\\.|[^\\\n])+?"""
private val escapedCharacter = Regex("""\\([\\*_\[\]()~`>#+\-.!|{}])""")
private val markdownPattern = Regex("""${escapedCharacter.pattern}|\*\*($EMPHASIZED_TEXT)\*\*|__($EMPHASIZED_TEXT)__|\*($EMPHASIZED_TEXT)\*|\b_($EMPHASIZED_TEXT)_\b|\[((?:\\.|[^\]\\])+)]\((https?://[^)\s]+)\)""")

/** Bold, italic and links, which is what descriptions use. */
private fun markdown(text: String, /** Null leaves out where links go. */ link: Color?): AnnotatedString = buildAnnotatedString {
    fun add(part: String) {
        var from = 0
        markdownPattern.findAll(part).forEach { found ->
            append(part.substring(from, found.range.first))
            val (plain, bold, otherBold, italic, otherItalic, label, address) = found.destructured
            when {
                // A sign that would mean something without the backslash.
                plain.isNotEmpty() -> append(plain)
                address.isNotEmpty() -> if (link == null) add(label) else withLink(LinkAnnotation.Url(address, TextLinkStyles(SpanStyle(link)))) { append(label.replace(escapedCharacter, "$1")) }
                (bold + otherBold).isNotEmpty() -> withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { add(bold + otherBold) }
                else -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { add(italic + otherItalic) }
            }
            from = found.range.last + 1
        }
        append(part.substring(from))
    }
    add(text)
}
