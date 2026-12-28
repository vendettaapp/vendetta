package party.cleo.vendetta.series

import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.HideTabs
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.browse.SectionModel
import party.cleo.vendetta.browse.sections
import party.cleo.vendetta.components.HideItem
import party.cleo.vendetta.components.ListStyle
import party.cleo.vendetta.components.LocalGenres
import party.cleo.vendetta.components.LocalIsBehindBar
import party.cleo.vendetta.components.LocalPreviewCover
import party.cleo.vendetta.components.LocalShowCovers
import party.cleo.vendetta.components.SeriesPlaceholder
import party.cleo.vendetta.components.StatRow
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.isOnImage
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.core.ChapterListContent
import party.cleo.vendetta.core.Choice
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.NumberLayout
import party.cleo.vendetta.core.SelectorLook
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.seriesPreview
import party.cleo.vendetta.core.seriesNotificationChoices
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.ChoiceBar
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LocalPullOffset
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Refreshing
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.StatusBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.contentWidth
import party.cleo.vendetta.design.horizontalInsets
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.page
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.downloads.DownloadMenu
import party.cleo.vendetta.library.CategoryPicker
import party.cleo.vendetta.library.LinkedTrackersScreen
import party.cleo.vendetta.library.SeriesReadingScreen
import party.cleo.vendetta.library.SignInButton
import party.cleo.vendetta.library.StatusChoices
import party.cleo.vendetta.library.TrackerMatchPrompt
import party.cleo.vendetta.library.TrackingCard
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.settings.AppSettings

// parity: series.tabs, series.about
@Composable
fun SeriesScreen(tracker: Tracker, id: String, preview: SeriesItem?) {
    val app = app
    val model = kept("series") { SeriesModel(tracker, id, preview, app) }
    val list = rememberLazyListState()
    // On a wide screen, what it is stands beside its chapters. They scroll by themselves there.
    // parity: series.wide
    val room = contentWidth
    val isSplit = room >= 840.dp
    val start = if (isSplit) minOf(room * 0.42f, 480.dp) else room
    val aside = rememberLazyListState()
    val content = if (isSplit) aside else list
    val page = rememberListStyle()
    val look = if (isSplit) page.withWidth(start) else page
    val wide = if (isSplit) page.withWidth(room - start) else page
    val info = model.info
    val chapters = model.chapters
    val view = chapters?.listed?.content
    LaunchedEffect(model) {
        // It may have changed while something else was open on top.
        model.reload()
        app.scope.launch {
            model.load()
            model.markVisited()
        }
    }
    LaunchedEffect(app.coverRevision, app.linkRevision, app.contentRevision, app.trackers, app.pageRevision, AppSettings.options.customLinks) { model.refresh() }
    LaunchedEffect(chapters, view?.resume?.id, chapters?.links, app.fullScreen == null) { if (app.fullScreen == null) chapters?.preload(view?.resume?.id) }

    val options = model.options
    val perform = LocalActionHandler.current
    var isNoting by remember { mutableStateOf(false) }
    var isNaming by remember { mutableStateOf(false) }

    val selection = chapters?.selection
    HideTabs(selection != null) { chapters?.selection = null }
    LaunchedEffect(model.tab) { chapters?.selection = null }

    val showCovers = info?.let { { app.fullScreen = { CoverViewer(tracker, model.key, it.title, it.cover) { app.fullScreen = null } } } }
    CompositionLocalProvider(LocalGenres provides info?.genres.orEmpty(), LocalShowCovers provides showCovers, LocalPreviewCover provides preview?.cover, LocalIsBehindBar provides !isSplit) {
        // The header brings a picture of its own.
        val hasArt = palette.isOnImage && (preview != null || model.sections.firstOrNull()?.content is Component.Header)
        Box(Modifier.fillMaxSize().page(palette)) {
            val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 64.dp
            Refreshing({ model.load(force = true) }, PaddingValues(top = top)) {
                if (!palette.isOnImage && !palette.style.hasGlow && !isEink) HeaderBackground(info?.cover ?: preview?.cover, list)
                val space = PaddingValues(top = top + 4.dp, bottom = if (selection == null) 24.dp else 112.dp)
                val edges = horizontalInsets.asPaddingValues()
                val direction = LocalLayoutDirection.current
                Row { LazyColumn(Modifier.width(start).fillMaxHeight(), list, contentPadding = space + if (isSplit) PaddingValues(start = edges.calculateStartPadding(direction)) else edges) {
                    val error = model.error
                    if (model.page == null) {
                        // As the page will have it, so that nothing jumps.
                        if (preview != null) component(seriesPreview(preview), "header", look, app)
                        return@LazyColumn item("state") {
                            if (error == null) Box(Modifier.padding(top = if (preview == null) 0.dp else 20.dp)) { SeriesPlaceholder(model.hadStatistics, hasButton = tracker.tracking != null) }
                            else ErrorView(error) { model.load() }
                        }
                    }
                    // What it is, then what can be done with it.
                    model.visibleSections().first.forEachIndexed { index, section ->
                        val content = section.content
                        if (content is Component.Numbers && content.v1.layout == NumberLayout.STRIP) item("numbers ${section.section.id}") { Box(Modifier.padding(top = if (index == 0) 0.dp else sectionGap)) { StatRow(content.v1.items) } }
                        else if (index == 0 && content != null) component(content, "header", look.withStyle(section.section.style), app)
                        else sections(listOf(section), look, app, sectionGap.takeIf { index > 0 }, "introduction", goesOn = false)
                    }
                    val stored = model.item
                    if (stored != null) item("buttons") { SeriesButtons(tracker, stored, chapters, view, Modifier.padding(top = sectionGap)) }
                    if (options.note.isNotEmpty()) item("note") { NoteBox(options.note, Modifier.padding(top = sectionGap)) { isNoting = true } }
                    if (stored != null) model.linkedTrackers.firstOrNull { it.needsChoice }?.let { other ->
                        item("link question") { TrackerMatchPrompt(other, Modifier.padding(top = sectionGap), { perform.open(Place.Own { LinkedTrackersScreen(tracker, stored) }) }) { model.dismissMatch(other) } }
                    }
                    if (!isSplit) seriesContents(model, look, app)
                }
                if (isSplit) LazyColumn(Modifier.weight(1f).fillMaxHeight(), aside, contentPadding = space + PaddingValues(end = edges.calculateEndPadding(direction))) { seriesContents(model, wide, app) } }
            }
            if (chapters != null && selection != null) {
                SelectionToolbar(selection) { chapters.selection = null }
                Box(Modifier.align(Alignment.BottomCenter)) { ChapterSelectionBar(chapters, selection) }
            } else if (chapters != null && view != null) ContinuePointButton(chapters, view, content, Modifier.align(Alignment.BottomEnd).windowInsetsPadding(horizontalInsets).padding(Sizes.margin))
            if (selection == null) SeriesBar(tracker, model, list, aside.takeIf { isSplit }, hasArt && !isSplit, { isNoting = true }) { isNaming = true }
        }
        if (chapters != null) ChapterListEffects(chapters, content)
        // parity: series.own-title
        if (isNaming && info != null) {
            // With an own title, the tracker's is the first of the others.
            val original = info.altTitles.firstOrNull()?.takeIf { options.title.isNotEmpty() }
            TextPromptDialog(
                T.series.ownTitle.trimEnd('…'), T.series.ownTitleText, T.common.save, info.title, info.title, keyboard = KeyboardOptions(KeyboardCapitalization.Sentences),
                other = original?.let { T.series.useTitle(it) to { model.updateOptions(options.copy(title = "")) } }, onClosed = { isNaming = false },
            ) { model.updateOptions(options.copy(title = it.trim())) }
        }
        if (isNoting) NoteEditor(options.note, { model.updateOptions(options.copy(note = it)) }) { isNoting = false }
    }
}

private val sectionGap = 20.dp

/** What it is with its numbers, and all else that stands above the tabs. Links wait in the menu. */
private fun SeriesModel.visibleSections(): Pair<List<SectionModel>, List<SectionModel>> {
    val above = sections.filter { it.section.tab == null && it.content !is Component.Buttons }
    return above.partition { it.content is Component.Numbers || it === above.first() }
}

/** What there is to read about it, and its chapters. */
private fun LazyListScope.seriesContents(model: SeriesModel, look: ListStyle, app: AppModel) {
    val page = model.page?.page ?: return
    val chapters = model.chapters
    sections(model.visibleSections().second, look, app, sectionGap, "above", goesOn = false) { if (chapters != null) chapters(chapters, look, app) }
    if (page.tabs.isNotEmpty()) item("tabs") { SeriesTabs(page.tabs, model.tab, Modifier.padding(top = sectionGap)) { model.tab = it } }
    sections(model.sections.filter { it.section.tab == model.tab }, look, app, sectionGap, model.tab) { if (chapters != null) chapters(chapters, look, app) }
}

@Composable
private fun SeriesTabs(tabs: List<Choice>, chosen: String, modifier: Modifier, pick: (String) -> Unit) {
    val kind = palette.style.tabs
    if (kind == SelectorLook.SLIDER && !palette.style.isTinted) return Segments(tabs.map { it.id to it.title }, chosen, modifier.padding(horizontal = Sizes.margin), pick)
    // The chosen one stands in the middle, where there is more than fits.
    val across = rememberScrollState()
    var place by remember { mutableStateOf<Rect?>(null) }
    LaunchedEffect(place, across.viewportSize) { place?.let { across.animateScrollTo((it.center.x - across.viewportSize / 2).toInt().coerceAtLeast(0)) } }
    val isStrip = kind == SelectorLook.FOLDER
    Box(
        modifier.fillMaxWidth().background(if (isStrip) palette.card else Color.Transparent)
            .horizontalScroll(across).padding(horizontal = if (isStrip) 0.dp else Sizes.margin),
    ) { ChoiceBar(tabs, chosen, kind, isLarge = true, onPlaced = { place = it }, pick = pick) }
    SelectionFeedback(chosen)
}

/** Following the series and reading it. Whichever is there alone gets all of the width. */
// parity: series.buttons, series.continue
@Composable
private fun SeriesButtons(tracker: Tracker, item: SeriesItem, chapters: ChapterListModel?, view: ChapterListContent?, modifier: Modifier) {
    val library = app.library
    val options = tracker.tracking
    val entry = library?.entry(item.id)
    // The place is kept while the chapters load.
    val canRead = chapters != null && chapters.links.isNotEmpty() && (view?.resume != null || view == null && chapters.error == null)
    val read = @Composable { size: Modifier ->
        val resume = view?.resume
        Pill(resume?.label ?: T.library.startReading, size, R.drawable.ic_play_arrow_fill, prominent = true, enabled = resume != null && chapters?.selection == null, height = 48.dp) {
            // Goes on where reading stopped.
            chapters?.chapters?.firstOrNull { it.id == resume?.id }?.let { chapters.open(it, view!!) }
        }
    }
    Column(modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp)) {
        if (options == null || library == null || entry != null) {
            if (options != null && entry != null) TrackingCard(tracker.id, options, item, entry.tracking) { library.set(it, item) }
            if (canRead) read(Modifier.fillMaxWidth())
        } else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (tracker.account == null) SignInButton(tracker, T.library.signInToTrack, Modifier.weight(1f), prominent = !canRead)
            else Menu({ StatusChoices(options, null) { library.set(Tracking(it, null, null, null), item) } }, Modifier.weight(1f)) { open ->
                Pill(T.library.addToLibrary, Modifier.fillMaxWidth(), R.drawable.ic_add, prominent = !canRead, height = 48.dp, onClick = open)
            }
            if (canRead) read(Modifier.weight(1f))
        }
        // parity: series.after-break
        val again = view?.recap
        val chapter = chapters?.chapters?.firstOrNull { it.id == again?.id }
        if (canRead && again != null && chapter != null) Text(
            again.label,
            Modifier.fillMaxWidth().pressable(enabled = chapters.selection == null) { chapters.open(chapter, view) }.heightIn(min = 40.dp).wrapContentHeight().semantics { role = Role.Button },
            style = Fonts.footnote.copy(fontWeight = FontWeight.Medium), color = palette.link, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Shows the title once the header has scrolled away. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SeriesBar(tracker: Tracker, model: SeriesModel, list: LazyListState, /** Beside it, on a wide screen. */ aside: LazyListState?, hasArt: Boolean, note: () -> Unit, name: () -> Unit) {
    val app = app
    val library = app.library
    val info = model.info
    val id = info?.id ?: model.preview?.id
    val entry = id?.let { library?.entry(it) }
    val isTracked = entry != null
    val far = with(LocalDensity.current) { 150.dp.roundToPx() }
    val showsTitle by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > far } }
    val isMoved by remember(aside) { derivedStateOf { list.canScrollBackward || aside?.canScrollBackward == true } }
    // White on the picture, as the words of the header.
    val isOnArt = hasArt && !showsTitle
    if (isOnArt) StatusBar(isDark = true)
    val front = if (isOnArt) Color.White else palette.text
    val options = model.options
    var isCategorizing by remember { mutableStateOf(false) }
    val back = LocalBack.current
    Box {
        // Where the name stands right below the bar, it would go under the buttons.
        AnimatedVisibility(showsTitle || isMoved && !hasArt, Modifier.matchParentSize(), fadeIn(), fadeOut()) { Box(Modifier.fillMaxSize().page(palette)) }
        TopAppBar(
            { AnimatedVisibility(showsTitle, enter = fadeIn(), exit = fadeOut()) { Text(info?.title ?: model.preview?.title.orEmpty(), style = Fonts.headline, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
            navigationIcon = { BackButton() },
            actions = {
                val perform = LocalActionHandler.current
                val buttons = model.buttons
                val item = model.item
                if (item != null) BarMenuButton(T.library.more, R.drawable.ic_more_vert) {
                    if (isTracked) Item(T.series.categories, R.drawable.ic_folder) { isCategorizing = true }
                    Item(if (options.note.isEmpty()) T.series.addANote else T.series.editNote, R.drawable.ic_sticky_note_2, onClick = note)
                    Item(T.series.ownTitle, R.drawable.ic_edit, onClick = name)
                    if (model.linkedTrackers.isNotEmpty()) Item(if (tracker.isBuiltIn) T.series.linkToATracker else T.series.otherTrackers, R.drawable.ic_sync) { perform.open(Place.Own { LinkedTrackersScreen(tracker, item) }) }
                    val chapters = model.chapters
                    if (chapters != null && chapters.links.isNotEmpty()) DownloadMenu(chapters, options.autoDownload) { model.updateOptions(options.copy(autoDownload = it)) }
                    val reading = remember(app.historyRevision, id) { id?.let { app.core.logErrors { seriesReadingStatistics(tracker.id, it, Dates.clock) } } }
                    if (reading != null) Item(T.statistics.yourReading, R.drawable.ic_bar_chart) { perform.open(Place.Own { SeriesReadingScreen(reading) }) }
                    // parity: series.reread
                    if (entry?.previousTracking != null) Item(T.library.stopRereading, R.drawable.ic_undo) { model.cancelReread() }
                    // parity: series.private, series.quiet
                    Gap()
                    Item(T.series.readPrivately, R.drawable.ic_visibility_off, checked = options.isPrivate) { model.updateOptions(options.copy(isPrivate = !options.isPrivate)) }
                    if (isTracked && AppSettings.options.notifiesNewChapters) {
                        val choices = seriesNotificationChoices()
                        val chosen = options.notifyAfterCount.takeIf { !options.isMuted }
                        Submenu(T.series.notifications, if (options.isMuted) R.drawable.ic_notifications_off else R.drawable.ic_notifications, choices.firstOrNull { it.afterCount == chosen }?.label) {
                            Choices(choices.map { it.afterCount to it.label }, chosen) { after -> model.updateOptions(options.copy(isMuted = after == null, notifyAfterCount = after ?: 0u)) }
                        }
                    }
                    if (buttons.isNotEmpty()) Gap()
                    buttons.forEach { Item(it.title, symbol(it.icon) ?: R.drawable.ic_arrow_outward) { perform(it.action) } }
                    Gap()
                    Item(T.pageEditor.editPage, R.drawable.ic_tune) { perform.open(Place.Own { SeriesPartsScreen(tracker, model.id) }) }
                    if (!isTracked) HideItem(item, back)
                }
                info?.let { SourcesButton(model.sources, tracker.id, it) }
            },
            colors = TopAppBarDefaults.topAppBarColors(Color.Transparent, Color.Transparent, front, palette.text, front),
        )
    }
    if (isCategorizing && library != null && id != null) CategoryPicker(library, listOf(id)) { isCategorizing = false }
}

/** The cover again, large and blurred, behind the header. */
@Composable
private fun HeaderBackground(cover: String?, list: LazyListState) {
    if (cover == null) return
    val pulled = LocalPullOffset.current
    val background = palette.background
    Box(
        Modifier.fillMaxWidth().height(460.dp)
            .graphicsLayer {
                translationY = if (list.firstVisibleItemIndex == 0) -list.firstVisibleItemScrollOffset.toFloat() else -size.height
                scaleX = (size.height + pulled()) / size.height
                scaleY = scaleX
                transformOrigin = TransformOrigin(0.5f, 0f)
            }
            .drawWithContent {
                drawContent()
                drawRect(Brush.verticalGradient(0f to background.copy(alpha = 0.55f), 0.5f to background.copy(alpha = 0.6f), 1f to background))
            },
    ) {
        // Android only blurs what is on screen since version 12. Before that, the picture itself is blurred.
        val canBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
        RemoteImage(cover, if (canBlur) Modifier.fillMaxSize().blur(40.dp) else Modifier.fillMaxSize(), pixels = 60, isBlurred = !canBlur)
    }
}
