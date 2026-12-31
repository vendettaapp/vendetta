package party.cleo.vendetta.reader

import android.content.pm.ActivityInfo
import android.media.AudioManager
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import java.time.LocalTime
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.DeviceLoad
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.usesTalkBack
import party.cleo.vendetta.comments.CommentsSheet
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Illustration as Drawing
import party.cleo.vendetta.core.ReaderBackground
import party.cleo.vendetta.core.ReaderInput
import party.cleo.vendetta.core.ReaderKey
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ReaderRotation
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SystemBars
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.IllustrationShapes
import party.cleo.vendetta.settings.IllustrationView

enum class ReaderSheet { SETTINGS, CHAPTERS, PAGES }

// parity: reader.bookmark, reader.keyboard, reader.modes, reader.screen
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReaderScreen(model: ReaderModel, close: () -> Unit) {
    val options = model.options
    val isDark = options.background != ReaderBackground.SYSTEM || isSystemInDarkTheme()
    var sheet by remember { mutableStateOf<ReaderSheet?>(null) }
    val isReading = model.current.isReady
    val showsControls = model.showsControls || !isReading
    val focus = remember { FocusRequester() }
    val audio = LocalContext.current.getSystemService(AudioManager::class.java)

    BackHandler(onBack = close)
    BackHandler(model.isScrubbing) { model.isScrubbing = false }
    LaunchedEffect(model.wantsClose) { if (model.wantsClose) close() }
    // Android can destroy and recreate the activity while the reader stays open.
    DisposableEffect(model) { onDispose { if (model.app.reader !== model) model.close() } }
    LaunchedEffect(model) { Connection.reconnected.collect { model.connectionRestored() } }
    LifecycleResumeEffect(model) {
        model.resume()
        onPauseOrDispose { model.saveProgress() }
    }
    // Otherwise the pages would continue in the background.
    LifecycleStartEffect(model) { onStopOrDispose { if (model.isAutomatic) model.pauseAutomatic(true) } }
    LaunchedEffect(AppLock.isLocked) { if (!AppLock.isLocked) model.appUnlocked() }
    ScreenAttributes(options, isAwake = model.keepsAwake && !AppLock.isLocked)
    LaunchedEffect(options.screenTimeout, model.isIdle) { model.waitForIdle() }
    val isDarkMode = isSystemInDarkTheme()
    LaunchedEffect(isDarkMode) {
        while (true) {
            model.darkModeAndHour = isDarkMode to LocalTime.now().hour
            delay(60_000)
        }
    }
    LaunchedEffect(model.mode) { model.switchAutomatic(false) }
    LaunchedEffect(options) { model.updateRebuilding() }
    // parity: reader.shows-zones
    var zones by remember { mutableStateOf<Drawing?>(null) }
    if (sheet == ReaderSheet.SETTINGS) DisposableEffect(Unit) {
        val oldZones = model.options.tapZonesIllustration(model.mode)
        onDispose { zones = model.options.tapZonesIllustration(model.mode).takeIf { it != oldZones } }
    }
    LaunchedEffect(zones) {
        delay(3000)
        zones = null
    }
    // The hidden pages and inpainting can change in the settings, and the download of the model can end later.
    LaunchedEffect(sheet, Inpainting.isReady) { if (sheet == null) model.updateHiddenParts() }
    // Shows the controls for a moment at the start, so that the user finds them.
    LaunchedEffect(model.reloadToken) {
        delay(2500)
        if (isReading && !model.isScrubbing && sheet == null && model.openComments == null && !usesTalkBack) {
            model.hideControls()
            model.tapZonesTutorial = model.app.core.logErrors { tapZonesTutorial(options, model.mode) }
            // Only one hint at a time.
            if (model.tapZonesTutorial == null) model.showEraseHint()
        }
    }
    LaunchedEffect(showsControls, sheet) { if (!showsControls || sheet != null) model.isScrubbing = false }
    LaunchedEffect(sheet, model.menuPage, model.chapterToMatch, model.openComments) { focus.requestFocus() }

    Themed(Palette.plain(isDark = isDark)) {
        SystemBars(isDark = !isEink && showsControls || options.background != ReaderBackground.WHITE && isDark, isHidden = !showsControls || model.eraseDraft != null || model.pageCrop != null || model.comparison != null)
        val backdrop by animateColorAsState(options.backgroundColor(model.displayedPaperColor), tween(300))
        // Lets a swipe from the edge turn the page instead of going back.
        // parity: reader.edge-swipes
        val usesEdgeSwipes = !showsControls && !model.mode.isLongStrip() && model.mode != ReaderMode.VERTICAL
        Box(Modifier.fillMaxSize().then(if (usesEdgeSwipes) Modifier.systemGestureExclusion() else Modifier).background(backdrop).focusRequester(focus).onKeyEvent { event ->
            val key = readerKey(event.key, event.isShiftPressed) ?: return@onKeyEvent false
            if (model.hasOverlay) {
                // All other keys belong to the overlay.
                if (key != ReaderKey.ESCAPE) return@onKeyEvent false
                if (event.type == KeyEventType.KeyDown) model.closeOverlay()
                return@onKeyEvent true
            }
            // The volume keys control the music then.
            // parity: reader.volume-keys
            val isVolume = key == ReaderKey.VOLUME_UP || key == ReaderKey.VOLUME_DOWN
            if (audio.isMusicActive && isVolume) return@onKeyEvent false
            // On an e-reader they are the buttons for pages, which turn them also below the controls.
            val state = model.state.copy(showsControls = showsControls && !(isEink && isVolume))
            val action = options.inputAction(ReaderInput.Key(key, event.nativeKeyEvent.repeatCount > 0), state) ?: return@onKeyEvent false
            if (event.type == KeyEventType.KeyDown) model.perform(action)
            true
        }.focusable()) {
            when (val state = model.current.state) {
                is ReaderChapter.State.Loading -> Spinner(Modifier.align(Alignment.Center))
                is ReaderChapter.State.Failed -> ChapterErrorView(model, state.error, Modifier.align(Alignment.Center))
                is ReaderChapter.State.Unmatched -> UnmatchedChapterView(model, model.current, Modifier.align(Alignment.Center))
                is ReaderChapter.State.Ready -> key(model.reloadToken, model.mode) {
                    // Left and right are those of the pages, whatever the language.
                    CompositionLocalProvider(LocalDirectionOfTexts provides LocalLayoutDirection.current, LocalLayoutDirection provides LayoutDirection.Ltr) {
                        Box(Modifier.fillMaxSize().colorFilters(options)) { if (model.mode.isLongStrip()) LongStripReader(model) else PagedReader(model) }
                    }
                }
            }
            FullRefresh(model.current.id to model.page)
            if (options.dimming > 0) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = options.dimming.toFloat())))
            if (!showsControls) {
                if (options.showsProgress && isReading) ProgressLine(model, Modifier.align(Alignment.BottomCenter))
                StatusLine(model, options)
                if (model.isAutomatic) Themed(Palette.plain(isDark = true)) { AutomaticBar(model, Modifier.align(Alignment.BottomCenter)) }
            }
            AnimatedVisibility(showsControls, enter = fadeIn(), exit = fadeOut()) {
                Themed(Palette.plain(isDark = true)) { Controls(model, close) { sheet = it } }
            }
            AnimatedContent(zones, transitionSpec = { fadeIn() togetherWith fadeOut() }) {
                // The first touch hides them.
                if (it != null) IllustrationShapes(it, Modifier.fillMaxSize().pointerInput(Unit) { awaitEachGesture { awaitFirstDown().consume(); zones = null } })
            }
            // The clock comes back above a sheet, and black on a drawing nobody can read it.
            if (isEink && !showsControls && (sheet != null || model.menuPage != null || model.openComments != null || model.chapterToMatch != null))
                Box(Modifier.fillMaxWidth().windowInsetsTopHeight(WindowInsets.statusBarsIgnoringVisibility).background(Color.White))
            Themed(Palette.plain(isDark = true)) {
                ReaderNotices(model, Modifier.align(Alignment.BottomCenter))
                AnimatedContent(model.tapZonesTutorial, transitionSpec = { fadeIn() togetherWith fadeOut() }) { if (it != null) TapZonesTutorial(it) { model.tapZonesTutorial = null } }
                AnimatedContent(model.eraseDraft, transitionSpec = { fadeIn() togetherWith fadeOut() }) { if (it != null) EraseScreen(model, it) }
                AnimatedContent(model.pageCrop, transitionSpec = { fadeIn() togetherWith fadeOut() }) { if (it != null) CropScreen(model, it) }
                AnimatedContent(model.comparison, transitionSpec = { fadeIn() togetherWith fadeOut() }) { if (it != null) SourceComparisonScreen(model, it) }
            }
        }
        when (sheet) {
            ReaderSheet.SETTINGS -> ReaderSettingsSheet(model) { sheet = null }
            ReaderSheet.CHAPTERS -> ReaderChapterList(model) { sheet = null }
            ReaderSheet.PAGES -> PageGridSheet(model) { sheet = null }
            null -> {}
        }
        model.openComments?.let { CommentsSheet(it) { model.openComments = null } }
        model.chapterToMatch?.let { chapter -> ChapterPicker(model, chapter) { model.chapterToMatch = null } }
        PageMenu(model)
    }
}

/** A moment of black takes away what earlier pages left on the screen of an e-reader. */
@Composable
private fun FullRefresh(place: Any) {
    val every = AppSettings.options.fullRefreshPages.toInt()
    if (!isEink || every == 0) return
    var turned by remember { mutableIntStateOf(0) }
    var isBlack by remember { mutableStateOf(false) }
    LaunchedEffect(place) {
        turned += 1
        if (turned % every != 0) return@LaunchedEffect
        try {
            isBlack = true
            delay(150)
        } finally { isBlack = false }
    }
    if (isBlack) Box(Modifier.fillMaxSize().background(Color.Black))
}

/** Sets the orientation, the brightness and the refresh rate of the screen, and whether it stays on, while the reader is open. */
@Composable
private fun ScreenAttributes(options: ReaderOptions, isAwake: Boolean) {
    val view = LocalView.current
    val activity = MainActivity.current ?: return
    DisposableEffect(isAwake) {
        view.keepScreenOn = isAwake
        onDispose { view.keepScreenOn = false }
    }
    LaunchedEffect(options.rotation) {
        activity.requestedOrientation = when (options.rotation) {
            ReaderRotation.FREE -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            ReaderRotation.PORTRAIT -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            ReaderRotation.LANDSCAPE -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        }
    }
    // Some phones limit apps to 60 Hz unless they ask for more.
    // parity: reader.fastest
    DisposableEffect(Unit) {
        val window = activity.window
        val display = view.display
        val fastestMode = display?.supportedModes.orEmpty().filter { it.physicalWidth == display.mode.physicalWidth && it.physicalHeight == display.mode.physicalHeight }.maxByOrNull { it.refreshRate }
        if (fastestMode != null && !DeviceLoad.isHigh) window.attributes = window.attributes.apply { preferredDisplayModeId = fastestMode.modeId }
        onDispose { window.attributes = window.attributes.apply { preferredDisplayModeId = 0 } }
    }
    // parity: reader.brightness
    val brightness = if (options.customBrightness) options.brightness.toFloat().coerceAtLeast(0.01f) else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
    DisposableEffect(brightness) {
        fun set(value: Float) { activity.window.attributes = activity.window.attributes.apply { screenBrightness = value } }
        set(brightness)
        onDispose { set(WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE) }
    }
    DisposableEffect(Unit) { onDispose { activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED } }
}

/** The error of a chapter that doesn't load. */
@Composable
private fun ChapterErrorView(model: ReaderModel, error: CoreException, modifier: Modifier) = Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
    ErrorView(error) { model.retry(model.current) }
    if (model.links.size > 1) Menu({ model.links.forEach { link -> Item(link.sourceName) { model.switchSource(link) } } }) { open -> Pill(T.reader.tryAnotherSource, onClick = open) }
}

/** Shows the tap zones over the user's first page. */
// parity: reader.lesson
@Composable
private fun TapZonesTutorial(picture: Drawing, close: () -> Unit) {
    BackHandler(onBack = close)
    Box(Modifier.fillMaxSize().background(if (isEink) Color.White else Color.Black.copy(alpha = 0.5f)).clickable(null, null, onClick = close).safeDrawingPadding().padding(24.dp), Alignment.Center) {
        Column(
            Modifier.widthIn(max = 320.dp).background(palette.sheet, RoundedCornerShape(28.dp)).clickable(null, null) {}.verticalScroll(rememberScrollState()).padding(24.dp),
            Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally,
        ) {
            Text(T.reader.whereToTap, style = Fonts.headline)
            IllustrationView(picture, 190.dp)
            Text(if (isEink) T.settings.darkGoesOnLightGoesBack else T.settings.blueGoesOnOrangeGoesBack, style = Fonts.subheadline, textAlign = TextAlign.Center)
            Pill(T.common.ok, Modifier.fillMaxWidth(), height = 44.dp, prominent = true, onClick = close)
        }
    }
}
