package party.cleo.vendetta.reader

import android.os.Build
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.LibraryPrompt
import party.cleo.vendetta.core.ReaderNotice
import party.cleo.vendetta.core.Undo
import party.cleo.vendetta.core.queueNotice
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.materialSymbol
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.settings.AppSettings

/** Shows a short message that disappears by itself. */
// parity: reader.notes
fun ReaderModel.showNotice(notice: ReaderNotice) { notices = queueNotice(notices, notice) }
fun ReaderModel.dismissNotice(notice: ReaderNotice) { notices -= notice }
/** Since Android 13 the system itself shows what was copied. */
fun ReaderModel.showCopiedNotice() { if (Build.VERSION.SDK_INT < 33) showNotice(ReaderNotice.Copied) }

/** Runs the action of a notice, or declines it. */
private fun ReaderModel.respond(notice: ReaderNotice, isAccepted: Boolean = true) {
    dismissNotice(notice)
    when (notice) {
        is ReaderNotice.Prompt -> answerPrompt(notice.kind, notice.chapter, isAccepted)
        is ReaderNotice.EraseHint, is ReaderNotice.SourceNotChanged, is ReaderNotice.ChapterStarted, is ReaderNotice.FavoriteRemoved, is ReaderNotice.Copied -> {}
        is ReaderNotice.FavoriteAdded -> {
            app.core.showErrors { removeFavoritePages(listOf(notice.page.id)) }
            loadFavorites()
        }
        is ReaderNotice.ContentHidden -> unhide(notice.hashes, offersUndo = false)
        is ReaderNotice.EraseSkipped -> unhide(listOf(notice.hash), offersUndo = false)
        is ReaderNotice.PagesSkipped -> chapter(notice.chapter)?.takeIf { notice.pageCount.toInt() in setOf(0, it.sourcePageCount) }?.let { chapter ->
            restorePages(chapter.allPages.filter { it.sourceIndex.toUInt() in notice.pageIndices })
            chapter.pages.firstOrNull { it.sourceIndex.toUInt() == notice.currentPage }?.let { viewer?.goTo(it, 0.0) }
        }
        is ReaderNotice.CoverChanged -> {
            app.core.showErrors { setCustomCover(tracker, item.id, notice.previous) }
            app.coversChanged()
        }
        is ReaderNotice.PartsRepeated -> chapter(notice.chapter.id)?.let { chapter -> app.scope.launch { failure { hide(notice.parts, chapter) }?.tell() } }
        is ReaderNotice.MarginsChanged -> {
            app.core.showErrors { changeReader(notice.scope, "padding", FormValue.Number(notice.previous)) }
            AppSettings.reload()
        }
        is ReaderNotice.LongStripDetected -> setMode(notice.alternativeMode)
        is ReaderNotice.SourceChanged -> app.core.showErrors {
            linkSource(tracker, item.id, notice.link)
            preferredLink = notice.link
            app.linksChanged()
        }
    }
}

/** Answers a question at the end of a chapter, for example whether to complete the series. */
// parity: reader.questions
fun ReaderModel.answerPrompt(kind: LibraryPrompt, chapter: Chapter, isAccepted: Boolean = true) {
    if (kind == LibraryPrompt.COMPLETE) completionChapter = null
    app.offerUndo(app.core.showErrors { answerLibraryPrompt(tracker, item, chapter, kind, isAccepted) } ?: return)
    app.librariesChanged()
    updateHistory()
}
/** Passes the saved history to the session. Has to be called when the user changes the progress elsewhere. */
fun ReaderModel.updateHistory() { logErrors { session.updateHistory(app.core.seriesHistory(tracker, item.id), app.core.chaptersMarkedUnread(tracker, item.id)) } }

@Composable
fun ReaderNotices(model: ReaderModel, modifier: Modifier = Modifier) {
    val accessibilityManager = LocalAccessibilityManager.current
    // A sheet offers it itself.
    val undoStep = model.app.pendingUndo?.takeIf { model.app.openSheets.isEmpty() && model.app.sheet == null }
    val undoneBefore = remember { model.app.undoCount }
    LaunchedEffect(model.app.undoCount) {
        if (model.app.undoCount == undoneBefore) return@LaunchedEffect
        model.updateHistory()
        model.updateHiddenParts()
    }
    // An undo step or a notice.
    val current: Any? = undoStep ?: model.notices.firstOrNull()
    LaunchedEffect(current) {
        if (current == null) return@LaunchedEffect
        val time = (((current as? ReaderNotice)?.durationSeconds() ?: 6.0) * 1000).toLong()
        // Android has a setting for a longer time.
        delay(accessibilityManager?.calculateRecommendedTimeoutMillis(time, containsText = true, containsControls = true) ?: time)
        if (current is ReaderNotice) model.dismissNotice(current) else model.app.dismissUndo()
    }
    AnimatedContent(
        // Above the slider and the buttons of automatic reading.
        current, modifier.safeDrawingPadding().padding(horizontal = Sizes.margin).padding(bottom = if (model.showsControls || model.isAutomatic) 150.dp else 24.dp),
        transitionSpec = { fadeIn() togetherWith fadeOut() using SizeTransform(clip = false) }, contentAlignment = Alignment.Center,
    ) { shown ->
        if (shown == null) return@AnimatedContent
        val notice = shown as? ReaderNotice
        val actionLabel = if (notice == null) T.undo.undo else notice.actionLabel()
        val pill = Modifier.clip(CircleShape).background(ControlBackground).edged(CircleShape).heightIn(min = 48.dp).semantics { liveRegion = LiveRegionMode.Polite }
        Row(
            if (notice != null && actionLabel == null) pill.clickable { model.dismissNotice(notice) }.padding(horizontal = 20.dp, vertical = 10.dp) else pill.padding(start = 20.dp, end = 8.dp),
            Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
        ) {
            notice?.symbol()?.let { Symbol(materialSymbol(it) ?: return@let, tint = OnPicture) }
            // parity: reader.saved
            Text(notice?.text() ?: (shown as Undo).label(), Modifier.weight(1f, fill = false), style = Fonts.subheadline, color = OnPicture, maxLines = 3, overflow = TextOverflow.Ellipsis)
            notice?.declineLabel()?.let { NoticeButton(it) { model.respond(notice, isAccepted = false) } }
            if (actionLabel != null) NoticeButton(actionLabel) { if (notice != null) model.respond(notice) else model.app.undoLastChange() }
        }
    }
}

@Composable
private fun NoticeButton(text: String, onClick: () -> Unit) = TextButton(onClick) { Text(text, style = Fonts.subheadline.semibold, color = OnPicture) }
