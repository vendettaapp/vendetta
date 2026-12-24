package party.cleo.vendetta.reader

import android.content.pm.ActivityInfo
import android.media.AudioManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.usesTalkBack
import party.cleo.vendetta.comments.CommentsSheet
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReaderBackdrop
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ReaderRotation
import party.cleo.vendetta.core.VolumeKeys
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SystemBars
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.series.ChapterSheet

enum class ReaderSheet { SETTINGS, CHAPTERS, PAGES }

// parity: reader.bookmark, reader.keyboard, reader.modes, reader.screen
@Composable
fun ReaderScreen(model: ReaderModel, close: () -> Unit) {
    val options = model.options
    val isDark = options.backdrop != ReaderBackdrop.SYSTEM || isSystemInDarkTheme()
    var sheet by remember { mutableStateOf<ReaderSheet?>(null) }
    val isReading = model.current.isReady
    val showsControls = model.showsControls || !isReading
    val focus = remember { FocusRequester() }
    val audio = LocalContext.current.getSystemService(AudioManager::class.java)

    BackHandler(onBack = close)
    BackHandler(model.isScrubbing) { model.isScrubbing = false }
    LaunchedEffect(model.wantsClose) { if (model.wantsClose) close() }
    DisposableEffect(model) { onDispose(model::close) }
    LaunchedEffect(model) { Connection.isBack.collect { model.loadFailedPages() } }
    LifecycleResumeEffect(model) {
        model.resume()
        onPauseOrDispose { model.remember() }
    }
    Held(options, isAwake = options.keepsAwake && !model.isAsleep)
    LaunchedEffect(model.mode) { model.automate(false) }
    // Controls are there to find them, and then out of the way.
    LaunchedEffect(model.visit) {
        delay(2500)
        if (isReading && !model.isScrubbing && sheet == null && model.commented == null && !usesTalkBack) model.showsControls = false
    }
    LaunchedEffect(showsControls, sheet) { if (!showsControls || sheet != null) model.isScrubbing = false }
    LaunchedEffect(sheet, model.menu, model.choosing, model.commented) { focus.requestFocus() }

    Themed(Palette(isDark = isDark)) {
        SystemBars(isDark = showsControls || options.backdrop != ReaderBackdrop.WHITE && isDark, isHidden = !showsControls)
        val backdrop by animateColorAsState(options.color(model.paper), tween(300))
        Box(Modifier.fillMaxSize().background(backdrop).focusRequester(focus).onKeyEvent { event ->
            val step = step(event.key, model.mode, options.volumeKeys.takeIf { !showsControls && !audio.isMusicActive } ?: VolumeKeys.OFF) ?: return@onKeyEvent false
            if (event.type == KeyEventType.KeyDown) if (step == 0) close() else model.turn(step)
            true
        }.focusable()) {
            when (val state = model.current.state) {
                is ReaderChapter.State.Loading -> Spinner(Modifier.align(Alignment.Center))
                is ReaderChapter.State.Failed -> Trouble(model, state.error, Modifier.align(Alignment.Center))
                is ReaderChapter.State.Unsure -> Unsure(model, Modifier.align(Alignment.Center))
                is ReaderChapter.State.Ready -> key(model.visit, model.mode) {
                    Box(Modifier.fillMaxSize().coloured(options)) { if (model.mode.isStrip()) StripPages(model) else PagedPages(model) }
                }
            }
            if (options.dim > 0) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = options.dim.toFloat())))
            if (!showsControls) {
                Status(model, options, Modifier.align(Alignment.BottomCenter))
                if (model.isAutomatic) Themed(Palette(isDark = true)) { AutomaticBar(model, Modifier.align(Alignment.BottomCenter)) }
            }
            AnimatedVisibility(showsControls, enter = fadeIn(), exit = fadeOut()) {
                Themed(Palette(isDark = true)) { Controls(model, close) { sheet = it } }
            }
        }
        when (sheet) {
            ReaderSheet.SETTINGS -> SettingsForReader(model) { sheet = null }
            ReaderSheet.CHAPTERS -> ChapterSheet(model) { sheet = null }
            ReaderSheet.PAGES -> PageSheet(model) { sheet = null }
            null -> {}
        }
        model.commented?.let { CommentsSheet(it) { model.commented = null } }
        model.choosing?.let { chapter -> ChapterPicker(model, chapter) { model.choosing = null } }
        PageMenu(model)
    }
}

/** Which ways up the app may be, and whether the screen stays on, until the reader is closed. */
@Composable
private fun Held(options: ReaderOptions, isAwake: Boolean) {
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
    DisposableEffect(Unit) { onDispose { activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED } }
}

/** The chapter that was asked for doesn't load. */
@Composable
private fun Trouble(model: ReaderModel, error: CoreException, modifier: Modifier) = Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
    ErrorView(error) { model.retry(model.current) }
    if (model.links.size > 1) Menu({ model.links.forEach { link -> Item(link.sourceName) { model.use(link) } } }) { open -> Pill(T.reader.tryAnotherSource, onClick = open) }
}
