package party.cleo.vendetta.reader

import party.cleo.vendetta.app.Texts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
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
import party.cleo.vendetta.core.chapterComments
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.materialSymbol
import party.cleo.vendetta.settings.AppSettings

/** Buttons keep their place when there is nothing to do for them. A menu doesn't have to. */
@Composable
private fun ReaderButton.isUseful(model: ReaderModel) = when (this) {
    ReaderButton.PAGES, ReaderButton.AUTOMATIC -> model.current.isReady
    ReaderButton.SOURCE -> model.links.size > 1
    ReaderButton.COMMENTS -> app.chapterComments.isNotEmpty()
    ReaderButton.SHARE -> model.address != null
    else -> true
}

/** Where chapters come from has the icon it has in the settings. The one of the core looks too much like that of the reading mode here. */
val ReaderButton.icon get() = if (this == ReaderButton.SOURCE) R.drawable.ic_extension else materialSymbol(symbol()) ?: R.drawable.ic_circle

val ReaderMode.icon
    get() = when (this) {
        ReaderMode.AUTOMATIC -> R.drawable.ic_auto_awesome
        ReaderMode.RIGHT_TO_LEFT -> R.drawable.ic_arrow_back
        ReaderMode.LEFT_TO_RIGHT -> R.drawable.ic_arrow_forward
        ReaderMode.VERTICAL -> R.drawable.ic_arrow_downward
        ReaderMode.STRIP -> R.drawable.ic_swipe_vertical
        ReaderMode.STRIP_WITH_GAPS -> R.drawable.ic_splitscreen
    }

/** What one of the core's buttons is right now, wherever it stands. */
private class ReaderAction(
    val name: String,
    @DrawableRes val icon: Int,
    /** For those that are on or off. */
    val isOn: Boolean? = null,
    /** What is chosen now. */
    val value: String? = null,
    val choices: (@Composable MenuScope.() -> Unit)? = null,
    /** Leads to what people say on another site, whose icon stands beside it. */
    val site: CommentsProvider? = null,
    val run: () -> Unit = {},
)

@Composable
private fun ReaderButton.action(model: ReaderModel, open: (ReaderSheet) -> Unit): ReaderAction {
    val context = LocalContext.current
    val options = model.options
    return when (this) {
        ReaderButton.CHAPTERS -> ReaderAction(label(), icon) { open(ReaderSheet.CHAPTERS) }
        ReaderButton.PAGES -> ReaderAction(label(), icon) { open(ReaderSheet.PAGES) }
        ReaderButton.SETTINGS -> ReaderAction(label(), icon) { open(ReaderSheet.SETTINGS) }
        ReaderButton.AUTOMATIC -> ReaderAction(if (model.isAutomatic) T.readerButton.stopAutomaticReading else label(), if (model.isAutomatic) R.drawable.ic_pause_fill else icon) {
            model.automate(!model.isAutomatic)
            if (model.isAutomatic) model.showsControls = false
        }
        ReaderButton.MODE -> ReaderAction(label(), model.mode.icon, value = Texts.said(model.mode.label()), choices = {
            ReaderMode.entries.filter { it != ReaderMode.AUTOMATIC }.forEach { mode -> Item(Texts.said(mode.label()), mode.icon, checked = mode == model.mode) { model.change(mode) } }
        })
        ReaderButton.ROTATION -> ReaderAction(label(), icon, value = Texts.said(options.rotation.label()), choices = {
            Choices(ReaderRotation.entries.map { it to Texts.said(it.label()) }, options.rotation, model::rotate)
        })
        ReaderButton.SOURCE -> ReaderAction(label(), icon, value = model.current.link?.sourceName, choices = {
            Choices(model.links.map { it to it.sourceName }, model.current.link, model::use)
        })
        ReaderButton.CROP -> ReaderAction(label(), icon, isOn = model.isCropped) { model.crop(!model.isCropped) }
        ReaderButton.BOOKMARK -> {
            val isMarked = model.current.id in model.bookmarks
            ReaderAction(label(), if (isMarked) R.drawable.ic_bookmark_fill else icon, isOn = isMarked) { model.bookmark(model.current.chapter) }
        }
        ReaderButton.COMMENTS -> {
            val sites = app.chapterComments
            val comment = { site: CommentsProvider -> model.commented = chapterComments(site.id, model.item.id, model.current.chapter) }
            if (sites.size > 1) ReaderAction(label(), icon, choices = { CommentChoices(comment) })
            else ReaderAction(label(), icon, site = sites.firstOrNull()) { sites.firstOrNull()?.let(comment) }
        }
        ReaderButton.SHARE -> ReaderAction(label(), icon) { model.address?.let { Browser.share(context, it) } }
    }
}

/** The ones that were chosen, at the bottom of the reader. */
@Composable
fun ReaderButtons(model: ReaderModel, open: (ReaderSheet) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    model.options.buttons.forEach { button ->
        key(button) {
            val action = button.action(model, open)
            val round = @Composable { run: () -> Unit -> Round(action.name, action.icon, button.isUseful(model), isOn = action.isOn, onClick = run) }
            if (action.choices != null) Menu(action.choices) { round(it) }
            else Box {
                round(action.run)
                action.site?.let { ProviderIcon(it, 18.dp, Modifier.align(Alignment.BottomEnd).offset(1.dp, 1.dp)) }
            }
        }
    }
}

/** What isn't a button at the bottom, and what is needed less often. */
@Composable
fun ReaderMenu(model: ReaderModel, open: (ReaderSheet) -> Unit) = Menu({
    ReaderButton.entries.filter { it !in model.options.buttons && it.isUseful(model) }.forEach { button ->
        val action = button.action(model, open)
        if (action.choices != null) Submenu(action.name, action.icon, action.value, action.choices)
        else if (action.site != null) CommentsItem(action.name, action.site, action.run)
        else Item(action.name, action.icon, checked = action.isOn == true, onClick = action.run)
    }
    if (model.hasPairs && !model.mode.isStrip() && !model.isAtTurn) Item(T.reader.shiftPairsByOne, R.drawable.ic_start, onClick = model::shiftPairs)
    if (model.current.lookup != null) Item(T.reader.wrongChapter, R.drawable.ic_format_list_bulleted) { model.choosing = model.current }
    Gap()
    model.address?.let { address ->
        val context = LocalContext.current
        Item(T.reader.openWebsite, R.drawable.ic_language) { Browser.open(context, address) }
    }
    val isPrivate = AppSettings.options.isPrivate
    // The series, or that it is 18+, can be why it is on.
    Item(T.reader.privateReading, R.drawable.ic_visibility_off, checked = model.isPrivate, enabled = isPrivate || !model.isPrivate) { AppSettings.change { it.copy(isPrivate = !isPrivate) } }
}) { show -> Round(T.common.more, R.drawable.ic_more_vert, onClick = show) }
