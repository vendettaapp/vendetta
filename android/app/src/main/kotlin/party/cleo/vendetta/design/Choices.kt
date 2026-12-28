package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Choice
import party.cleo.vendetta.core.SelectorLook

/** Parts of a screen, one of which is shown. */
@Composable
fun <T> Segments(options: List<Pair<T, String>>, selected: T, modifier: Modifier = Modifier, pick: (T) -> Unit) {
    BoxWithConstraints(modifier.fillMaxWidth().clip(palette.control).background(palette.fill.faded(0.6f)).edged(palette.control)) {
        // Long names get more room than short ones, so that five tabs of a series fit.
        val measurer = rememberTextMeasurer()
        val space = with(LocalDensity.current) { 20.dp.toPx() }
        val widths = options.map { (_, name) -> measurer.measure(name, Fonts.footnote.semibold, maxLines = 1).size.width + space }
        // Too much to be made smaller, as with large text.
        val scrolls = widths.sumOf { (it * 0.8f).toDouble() } > constraints.maxWidth
        Row(if (scrolls) Modifier.horizontalScroll(rememberScrollState()).padding(3.dp) else Modifier.padding(3.dp)) { options.forEachIndexed { index, (value, name) ->
            val on = value == selected
            Box(
                (if (scrolls) Modifier.width(with(LocalDensity.current) { widths[index].toDp() }) else Modifier.weight(widths[index])).clip(palette.control).background(if (!on) Color.Transparent else if (isEink) palette.primary else palette.background).selectable(on, role = Role.Tab) { pick(value) }
                    .heightIn(min = 42.dp).padding(horizontal = 4.dp),
                Alignment.Center,
            ) { Text(name, autoSize = TextAutoSize.StepBased(10.sp, Fonts.footnote.fontSize), style = Fonts.footnote.semibold, color = if (on && isEink) palette.onPrimary else if (on) palette.text else palette.muted, maxLines = 1) }
        } }
    }
    SelectionFeedback(selected)
}

@Composable
fun Field(
    text: String, onChange: (String) -> Unit, placeholder: String, modifier: Modifier = Modifier, @DrawableRes icon: Int? = null,
    clears: Boolean = false, keyboard: KeyboardOptions = KeyboardOptions.Default, style: TextStyle = Fonts.body, height: Dp = 44.dp,
    visual: VisualTransformation = VisualTransformation.None, /** What the system may fill in. */ fills: ContentType? = null,
    /** It is what a dialog is about. */ isAsked: Boolean = false, onSubmit: () -> Unit = {},
) {
    val focus = LocalFocusManager.current
    // At the end of what is there already, to go on with.
    var value by remember { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }
    if (value.text != text) value = value.copy(text, TextRange(text.length))
    val asked = remember { FocusRequester() }
    if (isAsked) LaunchedEffect(Unit) { asked.requestFocus() }
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(palette.fill.faded(0.6f)).edged(RoundedCornerShape(12.dp))
            .heightIn(min = height).padding(horizontal = 12.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Symbol(icon, size = 20.dp, tint = palette.muted)
        Box(Modifier.weight(1f), Alignment.CenterStart) {
            if (text.isEmpty()) Text(placeholder, Modifier.fillMaxWidth().clearAndSetSemantics {}, style = style, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value, {
                    value = it
                    if (it.text != text) onChange(it.text)
                }, Modifier.fillMaxWidth().focusRequester(asked).semantics {
                    contentDescription = placeholder
                    if (fills != null) contentType = fills
                }, textStyle = style.copy(color = palette.text), singleLine = true, visualTransformation = visual,
                keyboardOptions = keyboard, keyboardActions = KeyboardActions {
                    onSubmit()
                    if (keyboard.imeAction == ImeAction.Next) focus.moveFocus(FocusDirection.Next) else focus.clearFocus()
                }, cursorBrush = SolidColor(palette.link),
            )
        }
        if (clears && text.isNotEmpty()) {
            Box(Modifier.clip(CircleShape).clickable(role = Role.Button) { onChange("") }.padding(4.dp)) {
                Symbol(R.drawable.ic_close, T.common.clear, size = 18.dp, tint = palette.muted)
            }
        }
    }
}

@Composable
fun SearchField(text: String, onChange: (String) -> Unit, placeholder: String, modifier: Modifier = Modifier, onSubmit: () -> Unit = {}) = Field(
    text, onChange, placeholder, modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp), R.drawable.ic_search, clears = true,
    keyboard = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search), onSubmit = onSubmit,
)

/** One of a few, in the style's way. [isLarge] is for parts of a page rather than what one section shows. */
@Composable
fun ChoiceBar(choices: List<Choice>, selected: String?, look: SelectorLook, modifier: Modifier = Modifier, isLarge: Boolean = false, /** All share the whole width. */ isFull: Boolean = false, /** Told where the chosen one is, to scroll there. */ onPlaced: ((Rect) -> Unit)? = null, pick: (String) -> Unit) {
    val palette = palette
    val bar = when (look) {
        SelectorLook.SLIDER -> modifier.clip(palette.control).background(palette.fill.faded(0.6f)).edged(palette.control).padding(2.dp)
        SelectorLook.JOINED -> modifier.clip(palette.control).background(palette.card).border(1.dp, palette.border, palette.control)
        SelectorLook.UNDERLINE -> if (isLarge) modifier.drawBehind { drawRect(palette.border, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx())) } else modifier
        SelectorLook.FOLDER -> modifier.background(palette.card)
    }
    val font = (if (isLarge) Fonts.subheadline else Fonts.footnote).semibold
    val measurer = rememberTextMeasurer()
    Row(bar) {
        choices.forEachIndexed { index, option ->
            val on = option.id == selected
            val (color, space) = when (look) {
                SelectorLook.SLIDER -> (if (on) palette.onSelected else palette.muted) to if (isLarge) 14.dp else 11.dp
                SelectorLook.JOINED -> (if (on && isEink) palette.onPrimary else if (on) palette.text else palette.muted) to 12.dp
                SelectorLook.UNDERLINE -> (if (on) palette.text else palette.muted) to if (isLarge) 14.dp else 9.dp
                SelectorLook.FOLDER -> (if (on) palette.text else palette.muted) to if (isLarge) 16.dp else 12.dp
            }
            val cell = when (look) {
                SelectorLook.SLIDER -> Modifier.clip(palette.control).background(if (on) palette.selected else Color.Transparent)
                    .then(if (on && palette.style.isTinted) Modifier.border(1.dp, palette.primary.faded(0.4f), palette.control) else Modifier)
                SelectorLook.FOLDER -> Modifier.background(if (on) palette.background else Color.Transparent)
                SelectorLook.JOINED -> Modifier.background(if (!on) Color.Transparent else if (isEink) palette.primary else palette.primary.copy(alpha = 0.3f)).drawBehind { if (index > 0) drawRect(palette.border, size = Size(1.dp.toPx(), size.height)) }
                SelectorLook.UNDERLINE -> Modifier.background(if (on && isLarge) palette.primary.faded(0.14f) else Color.Transparent)
                    .drawBehind { if (on) drawRect(palette.primary, Offset(0f, size.height - 2.dp.toPx()), Size(size.width, 2.dp.toPx())) }
            }
            val told = if (on && onPlaced != null) Modifier.onPlaced { onPlaced(it.boundsInParent()) } else Modifier
            // Long names get more room than short ones.
            val share = if (isFull) Modifier.weight(measurer.measure(option.title, font, maxLines = 1).size.width + with(LocalDensity.current) { (space * 2).toPx() }) else Modifier
            Box(share.then(told).then(cell).selectable(on, role = Role.Tab) { pick(option.id) }.heightIn(min = if (isLarge) 44.dp else if (isFull) 36.dp else 30.dp).padding(horizontal = space), Alignment.Center) {
                Text(option.title, style = font, color = color, maxLines = 1, softWrap = false)
            }
        }
    }
}
