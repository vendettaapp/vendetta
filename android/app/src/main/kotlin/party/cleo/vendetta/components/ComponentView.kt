package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.comments
import party.cleo.vendetta.core.Action
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoverSize
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.SeriesSet
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Styled
import party.cleo.vendetta.design.Waiting
import party.cleo.vendetta.design.names
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.settings.AppSettings

/** How lists of series show on a screen, and in which style. */
data class ListLook(private val room: Dp, /** 0 for as many as fit. */ private val chosen: Int, val palette: Palette, val showsCovers: Boolean, /** Something newer is on its way. */ val isOld: Boolean = false, /** What it draws only stands for what comes. */ val isLoading: Boolean = false) {
    val columns get() = if (chosen > 0) chosen else fitting(Sizes.gridMinimum * palette.style.cardScale.toFloat())
    fun fitting(width: Dp) = ((room + Sizes.gap) / (width + Sizes.gap)).toInt().coerceAtLeast(1)
    fun with(style: String?) = copy(palette = palette.with(style))
}

@Composable
fun rememberLook(showsCovers: Boolean = false): ListLook {
    val window = LocalWindowInfo.current.containerDpSize
    val (upright, sideways) = AppSettings.options.run { columns.toInt() to columnsSideways.toInt() }
    val chosen = when {
        window.width < window.height || window.height >= 480.dp -> upright
        // A phone on its side has room for twice as many.
        sideways == 0 -> upright * 2
        else -> sideways
    }
    return ListLook(window.width - Sizes.margin * 2, chosen, palette, showsCovers)
}

/** Draws any component a plugin can return. What it looks like comes from the style, in one place for each. */
fun LazyListScope.component(component: Component, id: String, look: ListLook, app: AppModel, chapters: LazyListScope.() -> Unit = {}) {
    fun single(content: @Composable () -> Unit) = item(id, component.javaClass) { Drawn(look) { content() } }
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
        is Component.Pictures -> gallery(component.v1, id, look)
        is Component.Buttons -> single { ActionRow(component.v1.buttons) }
        is Component.Chapters -> chapters()
        is Component.Unsupported -> {}
    }
}

/** The same component with bars instead of words, until there is something to show in it. */
fun LazyListScope.placeholder(component: Component, id: String, look: ListLook, app: AppModel) = component(samples.getOrPut(component) { component.sample() }, id, look.copy(isLoading = true), app)

private val samples = mutableMapOf<Component, Component>()

/** Nothing yet, but in the shape it will have. */
fun shape(layout: SeriesLayout): Component = Component.Series(SeriesSet(emptyList(), emptyList(), layout, CoverSize.MEDIUM, false, 3u, false, null))

/** Below each other. Each is a part of the page by itself, so that only those on the screen are drawn. */
fun <T> LazyListScope.each(all: List<T>, id: String, kind: Any, look: ListLook, gap: Dp = 0.dp, name: ((T) -> List<String?>)? = null, content: @Composable (Int, T) -> Unit) {
    val names = name?.let { all.names(it) }
    itemsIndexed(all, { index, _ -> "$id ${names?.get(index) ?: index}" }, { _, _ -> kind }) { index, item -> Box(Modifier.padding(top = if (index == 0) 0.dp else gap)) { Drawn(look, index > 0) { content(index, item) } } }
}

/** In the section's own style. */
@Composable
fun Drawn(look: ListLook, /** Another part of it says that it loads. */ isSilent: Boolean = false, content: @Composable () -> Unit) = Styled(look.palette) {
    if (look.isLoading) Waiting(isSilent = isSilent) { content() }
    else {
        val alpha by animateFloatAsState(if (look.isOld) 0.6f else 1f)
        Box(Modifier.graphicsLayer { this.alpha = alpha }) { content() }
    }
}

// The components that sites use besides rails, grids and lists. Each draws itself in any style.
// parity: page.more-components

/** Whatever opens something, or stands there by itself. */
@Composable
fun Opens(action: Action?, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val perform = LocalPerform.current
    Box(if (action == null) modifier else modifier.pressable { perform(action) }) { content() }
}
