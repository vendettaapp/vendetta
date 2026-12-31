package party.cleo.vendetta.reader

import kotlinx.coroutines.launch
import party.cleo.vendetta.app.Texts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.CommentChoices
import party.cleo.vendetta.comments.CommentsItem
import party.cleo.vendetta.comments.ProviderIcon
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.core.ReaderButton
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderRotation
import party.cleo.vendetta.core.chapterCommentsPage
import party.cleo.vendetta.core.ReaderContext
import party.cleo.vendetta.core.availableReaderButtons
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.materialSymbol
import party.cleo.vendetta.settings.AppSettings

@Composable
private fun availableButtons(model: ReaderModel): List<ReaderButton> {
    val context = ReaderContext(
        hasPages = model.current.isReady, sourceCount = model.links.size.toUInt(), releaseCount = model.current.releases.size.toUInt(), hasComments = app.chapterComments.isNotEmpty(),
        hasUrl = model.chapterUrl != null, hasPairs = model.hasPairs, mode = model.mode, isAtTransition = model.isAtTransition,
    )
    return remember(context) { availableReaderButtons(context) }
}

/** The source button has the icon that sources have in the settings. The core's symbol looks too similar to the one of the reading mode. */
val ReaderButton.icon get() = if (this == ReaderButton.SOURCE) R.drawable.ic_extension else materialSymbol(symbol()) ?: R.drawable.ic_circle

val ReaderMode.icon
    get() = when (this) {
        ReaderMode.AUTOMATIC -> R.drawable.ic_auto_awesome
        ReaderMode.RIGHT_TO_LEFT -> R.drawable.ic_arrow_back
        ReaderMode.LEFT_TO_RIGHT -> R.drawable.ic_arrow_forward
        ReaderMode.VERTICAL -> R.drawable.ic_arrow_downward
        ReaderMode.LONG_STRIP -> R.drawable.ic_swipe_vertical
        ReaderMode.LONG_STRIP_WITH_GAPS -> R.drawable.ic_splitscreen
    }

/** The current state of a reader button, for the bottom bar and the menu. */
private class ReaderButtonState(
    val name: String,
    @DrawableRes val icon: Int,
    /** Null if the button isn't a toggle. */
    val isOn: Boolean? = null,
    /** The selected choice. */
    val value: String? = null,
    val choices: (@Composable MenuScope.() -> Unit)? = null,
    /** The site that the button opens comments on. Its icon is shown. */
    val site: CommentsProvider? = null,
    val onClick: () -> Unit = {},
)

@Composable
private fun ReaderButton.state(model: ReaderModel, open: (ReaderSheet) -> Unit): ReaderButtonState {
    val context = LocalContext.current
    val options = model.options
    return when (this) {
        ReaderButton.CHAPTERS -> ReaderButtonState(label(), icon) { open(ReaderSheet.CHAPTERS) }
        ReaderButton.PAGES -> ReaderButtonState(label(), icon) { open(ReaderSheet.PAGES) }
        ReaderButton.SETTINGS -> ReaderButtonState(label(), icon) { open(ReaderSheet.SETTINGS) }
        ReaderButton.AUTOMATIC -> ReaderButtonState(if (model.isAutomatic) T.readerButton.stopAutomaticReading else label(), if (model.isAutomatic) R.drawable.ic_pause_fill else icon) {
            model.switchAutomatic(!model.isAutomatic)
            if (model.isAutomatic) model.showsControls = false
        }
        ReaderButton.MODE -> ReaderButtonState(label(), model.mode.icon, value = Texts.observed(model.mode.label()), choices = {
            ReaderMode.entries.filter { it != ReaderMode.AUTOMATIC }.forEach { mode -> Item(Texts.observed(mode.label()), mode.icon, checked = mode == model.mode) { model.setMode(mode) } }
        })
        ReaderButton.ROTATION -> ReaderButtonState(label(), icon, value = Texts.observed(options.rotation.label()), choices = {
            Choices(ReaderRotation.entries.map { it to Texts.observed(it.label()) }, options.rotation, model::setRotation)
        })
        ReaderButton.SOURCE -> ReaderButtonState(label(), icon, value = model.current.link?.sourceName, choices = {
            if (model.links.size > 1) {
                Choices(model.links.map { it to it.sourceName }, model.current.link) { model.switchSource(it) }
                Gap()
                Item(T.reader.compareSources, enabled = model.canCompareSources) { model.compareSources() }
            }
            // parity: reader.releases
            val releases = model.current.releases
            if (releases.isNotEmpty()) {
                if (model.links.size > 1) Gap()
                Title(T.reader.releases)
                Choices(releases.map { it to it.releaseLabel() }, model.current.sourceChapter, model::openRelease)
            }
        })
        ReaderButton.CROP -> ReaderButtonState(label(), icon, isOn = model.isCropped) { model.setCrop(!model.isCropped) }
        ReaderButton.BOOKMARK -> {
            val isBookmarked = model.current.id in model.bookmarks
            ReaderButtonState(label(), if (isBookmarked) R.drawable.ic_bookmark_fill else icon, isOn = isBookmarked) { model.toggleBookmark(model.current.chapter) }
        }
        ReaderButton.FAVORITE_PAGE -> {
            val page = model.current.pages.getOrNull(model.page)
            val isFavorite = page?.let(model::favorite) != null
            ReaderButtonState(label(), if (isFavorite) R.drawable.ic_favorite_fill else icon, isOn = isFavorite) { if (page != null) model.app.scope.launch { model.toggleFavorite(page) } }
        }
        ReaderButton.COMMENTS -> {
            val sites = app.chapterComments
            val comment = { site: CommentsProvider -> model.openComments = chapterCommentsPage(site.id, model.item.id, model.current.chapter) }
            if (sites.size > 1) ReaderButtonState(label(), icon, choices = { CommentChoices(comment) })
            else ReaderButtonState(label(), icon, site = sites.firstOrNull()) { sites.firstOrNull()?.let(comment) }
        }
        ReaderButton.SHARE -> ReaderButtonState(label(), icon) { model.chapterUrl?.let { Browser.share(context, it) } }
        // parity: reader.shift-pairs
        ReaderButton.SHIFT_PAGE_PAIRS -> ReaderButtonState(label(), icon, isOn = model.isShifted, onClick = model::shiftPairs)
    }
}

/** The buttons at the bottom of the reader. */
@Composable
fun ReaderButtons(model: ReaderModel, open: (ReaderSheet) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    val available = availableButtons(model)
    model.options.buttons.forEach { button ->
        key(button) {
            val state = button.state(model, open)
            val round = @Composable { onClick: () -> Unit -> RoundButton(state.name, state.icon, button in available, isOn = state.isOn, onClick = onClick) }
            if (state.choices != null) Menu(state.choices) { round(it) }
            else Box {
                round(state.onClick)
                state.site?.let { ProviderIcon(it, 18.dp, Modifier.align(Alignment.BottomEnd).offset(1.dp, 1.dp)) }
            }
        }
    }
}

/** The menu with all actions that have no button at the bottom. */
@Composable
fun ReaderMenu(model: ReaderModel, open: (ReaderSheet) -> Unit) = Menu({
    availableButtons(model).filter { it !in model.options.buttons }.forEach { button ->
        val state = button.state(model, open)
        if (state.choices != null) Submenu(state.name, state.icon, state.value, state.choices)
        else if (state.site != null) CommentsItem(state.name, state.site, state.onClick)
        else Item(state.name, state.icon, checked = state.isOn == true, onClick = state.onClick)
    }
    if (model.current.lookup != null) Item(T.reader.wrongChapter, R.drawable.ic_format_list_bulleted) { model.chapterToMatch = model.current }
    Gap()
    if (!model.isFromSeries) Item(T.downloads.openSeries, R.drawable.ic_book, onClick = model::showSeries)
    model.chapterUrl?.let { url ->
        val context = LocalContext.current
        Item(T.reader.openWebsite, R.drawable.ic_language) { Browser.open(context, url) }
    }
    val isPrivate = AppSettings.options.isPrivate
    // Private reading can also be on for the series, or because it is 18+. The switch can't turn that off.
    Item(T.reader.privateReading, R.drawable.ic_visibility_off, checked = model.isPrivate, enabled = isPrivate || !model.isPrivate) { AppSettings.update { it.copy(isPrivate = !isPrivate) } }
}) { show -> RoundButton(T.common.more, R.drawable.ic_more_vert, onClick = show) }
