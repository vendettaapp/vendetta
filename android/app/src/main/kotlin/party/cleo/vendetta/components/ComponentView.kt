package party.cleo.vendetta.components

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.comments
import party.cleo.vendetta.core.Action
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoverSize
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.SeriesSet
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.PlaceholderGroup
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Styled
import party.cleo.vendetta.design.contentWidth
import party.cleo.vendetta.design.names
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.settings.AppSettings

/** How lists of series show on a screen, and in which style. */
data class ListStyle(private val availableWidth: Dp, /** 0 for as many as fit. */ private val selectedColumns: Int, val palette: Palette, val showsCovers: Boolean, /** Something newer is on its way. */ val isOutdated: Boolean = false, /** What it draws only stands for what comes. */ val isLoading: Boolean = false, private val textScale: Float = 1f) {
    val columns get() = if (selectedColumns > 0) selectedColumns else fitting(Sizes.gridMinimum * palette.style.cardScale.toFloat())
    fun fitting(width: Dp) = ((availableWidth + Sizes.gap) / (width + Sizes.gap)).toInt().coerceAtLeast(1)
    /** For lists of rows. */
    val rowColumns get() = fitting(Sizes.rowMinimum * textScale).coerceAtMost(2)
    /** For tiles with the number of a chapter. */
    fun chapterColumns(needsWideTiles: Boolean) = fitting((if (needsWideTiles) 100.dp else 56.dp) * textScale)
    /** In a part of the screen. */
    fun withWidth(width: Dp) = copy(availableWidth = width - Sizes.margin * 2, selectedColumns = 0)
    fun withStyle(style: String?) = copy(palette = palette.withStyle(style))
}

@Composable
fun rememberListStyle(showsCovers: Boolean = false): ListStyle {
    val window = LocalWindowInfo.current.containerDpSize
    val (upright, sideways) = AppSettings.options.run { columns.toInt() to landscapeColumns.toInt() }
    val chosen = when {
        window.width < window.height || window.height >= 480.dp -> upright
        // A phone on its side has room for twice as many.
        sideways == 0 -> upright * 2
        else -> sideways
    }
    return ListStyle(contentWidth - Sizes.margin * 2, chosen, palette, showsCovers, textScale = LocalDensity.current.fontScale)
}

/** Draws any component a plugin can return. What it looks like comes from the style, in one place for each. */
fun LazyListScope.component(component: Component, id: String, look: ListStyle, app: AppModel, chapters: LazyListScope.() -> Unit = {}) {
    fun single(content: @Composable () -> Unit) = item(id, component.javaClass) { ComponentContent(look) { content() } }
    when (component) {
        is Component.Series -> series(component.v1, id, look, app)
        is Component.Collections -> collections(component.v1, id, look)
        is Component.Links -> links(component.v1, id, look)
        is Component.Chips -> chips(component.v1, id, look)
        is Component.Header -> single { SeriesHeader(component.v1) }
        is Component.People -> people(component.v1, id, look)
        is Component.Numbers -> numbers(component.v1, id, look)
        is Component.Facts -> single { FactList(component.v1.rows) }
        is Component.Text -> single { TextView(component.v1) }
        is Component.Comments -> comments(component.v1, id, look)
        is Component.Images -> gallery(component.v1, id, look)
        is Component.Buttons -> single { ActionRow(component.v1.buttons) }
        is Component.Chapters -> chapters()
        is Component.Unsupported -> {}
    }
}

/** The same component with bars instead of words, until there is something to show in it. */
fun LazyListScope.placeholder(component: Component, id: String, look: ListStyle, app: AppModel) = component(PLACEHOLDERS.getOrPut(component) { component.sample() }, id, look.copy(isLoading = true), app)

private val PLACEHOLDERS = mutableMapOf<Component, Component>()

/** Nothing yet, but in the shape it will have. */
fun placeholderShape(layout: SeriesLayout): Component = Component.Series(SeriesSet(emptyList(), emptyList(), layout, CoverSize.MEDIUM, false, 3u, false, null))

/** Below each other. Each is a part of the page by itself, so that only those on the screen are drawn. */
fun <T> LazyListScope.each(all: List<T>, id: String, kind: Any, look: ListStyle, gap: Dp = 0.dp, name: ((T) -> List<String?>)? = null, content: @Composable (Int, T) -> Unit) {
    val names = name?.let { all.names(it) }
    itemsIndexed(all, { index, _ -> "$id ${names?.get(index) ?: index}" }, { _, _ -> kind }) { index, item -> Box(Modifier.padding(top = if (index == 0) 0.dp else gap)) { ComponentContent(look, index > 0) { content(index, item) } } }
}

/** The same with two in a row where there is room for them. What it draws gets the number of its row as well, for its stripes. */
fun <T> LazyListScope.rows(all: List<T>, id: String, kind: Any, look: ListStyle, name: ((T) -> Any)? = null, columns: Int = look.rowColumns, content: @Composable LazyItemScope.(index: Int, row: Int, T) -> Unit) {
    items((all.size + columns - 1) / columns, { row -> "$id ${name?.invoke(all[row * columns]) ?: row}" }, { kind }) { row ->
        if (columns == 1) return@items content(row, row, all[row])
        Row {
            repeat(columns) { place ->
                val index = row * columns + place
                Box(Modifier.weight(1f)) { all.getOrNull(index)?.let { this@items.content(index, row, it) } }
            }
        }
    }
}

/** In the section's own style. */
@Composable
fun ComponentContent(look: ListStyle, /** Another part of it says that it loads. */ isSilent: Boolean = false, content: @Composable () -> Unit) = Styled(look.palette) {
    if (look.isLoading) PlaceholderGroup(isSilent = isSilent) { content() }
    else {
        // There is one for every row, so it costs nothing until something newer is on its way.
        val fade = remember { Array(1) { if (look.isOutdated) Animatable(0.6f) else null } }
        if (look.isOutdated && fade[0] == null) fade[0] = Animatable(1f)
        val light = fade[0]
        if (light != null) LaunchedEffect(look.isOutdated) { light.animateTo(if (look.isOutdated) 0.6f else 1f) }
        Box(if (light == null) Modifier else Modifier.graphicsLayer { alpha = light.value }) { content() }
    }
}

// The components that sites use besides rails, grids and lists. Each draws itself in any style.
// parity: page.more-components

/** Whatever opens something, or stands there by itself. */
@Composable
fun ActionLink(action: Action?, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val perform = LocalActionHandler.current
    Box(if (action == null) modifier else modifier.pressable { perform(action) }) { content() }
}
