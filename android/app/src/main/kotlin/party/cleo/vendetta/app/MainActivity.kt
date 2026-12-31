package party.cleo.vendetta.app

import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.KeyEvent
import android.view.MotionEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.compositionContext
import androidx.compose.ui.platform.createLifecycleAwareWindowRecomposer
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import party.cleo.vendetta.R
import party.cleo.vendetta.components.SeriesMenuSheets
import party.cleo.vendetta.core.AppShortcutKind
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogOption
import party.cleo.vendetta.core.setAppInForeground
import party.cleo.vendetta.design.EinkMotion
import party.cleo.vendetta.design.EinkScrolling
import party.cleo.vendetta.design.EinkTextSize
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.SystemBars
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.UndoBar
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.isTurnedByButtons
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.rememberPalette
import party.cleo.vendetta.design.statusBars
import party.cleo.vendetta.design.turnListPage
import party.cleo.vendetta.downloads.DownloadService
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.BackupFolder
import party.cleo.vendetta.settings.LockView
import party.cleo.vendetta.settings.MissingLockDialog
import party.cleo.vendetta.settings.Notifications
import party.cleo.vendetta.settings.StartupPrompts
import party.cleo.vendetta.sources.SiteCheck
import party.cleo.vendetta.sources.SiteCheckScreen
import party.cleo.vendetta.sources.SourceWebsite
import party.cleo.vendetta.sources.SourceWebsiteScreen

private val Intent.files: List<Uri> get() = when (action) {
    Intent.ACTION_VIEW -> listOfNotNull(data)
    Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(this, Intent.EXTRA_STREAM, Uri::class.java))
    Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(this, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
    else -> emptyList()
}.filter { it.scheme == ContentResolver.SCHEME_CONTENT }

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        current = this
        FrameMeter.add(window.decorView)
        enableEdgeToEdge()
        EinkMotion.usual = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        window.decorView.compositionContext = window.decorView.createLifecycleAwareWindowRecomposer(EinkMotion, lifecycle)
        // Not again when Android brings back what it had closed.
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) onNewIntent(intent)
        val calls = VendettaApp.context.model?.getOrNull()?.externalRequestCount ?: 0
        // Not when only the window was closed: then the app still has its sheet, or closed it since.
        val sheet = savedInstanceState?.getInt(SHEET, -1)?.takeIf { VendettaApp.context.model == null }?.let(AppSheet.restorable::getOrNull)
        savedInstanceState?.getInt(OPENINGS)?.takeIf { it > 0 }?.let(VendettaApp.context::restoreOpenCount)
        lifecycleScope.launch {
            val app = VendettaApp.context.start().getOrNull()
            if (sheet != null && app?.externalRequestCount == calls) app.sheet = sheet
            // After the app was swiped away it starts anew.
            if (savedInstanceState != null) app?.restoreOpenChapter(calls)
        }
        // Until it is there, the window looks as it did when it opened. What the screens keep is found by the keys around them,
        // so those have to be the same after Android closed the app: a number, not the model.
        setContent {
            // Makes Android log the time until the library is open, as "Fully drawn".
            ReportDrawnWhen { VendettaApp.context.model != null }
            VendettaApp.context.model?.fold(
                { key(VendettaApp.context.openCount) { CompositionLocalProvider(LocalApp provides it) { RootView() } } },
                { RecoveryScreen((it as? CoreException)?.detail ?: it.toString()) },
            ) ?: OpeningScreen()
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putInt(OPENINGS, VendettaApp.context.openCount)
        outState.putInt(SHEET, AppSheet.restorable.indexOf(VendettaApp.context.model?.getOrNull()?.sheet))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        lifecycleScope.launch {
            VendettaApp.context.start().onSuccess { app ->
                Notifications.openSeries(intent, app)
                val files = intent.files
                val text = if (intent.action == Intent.ACTION_SEND) intent.getStringExtra(Intent.EXTRA_TEXT) else intent.dataString
                if (files.isNotEmpty()) app.open(files) else text?.let(app::open)
            }
        }
    }

    /** Android itself only knows it on some devices. Whatever is typed in or read with it has had it before. */
    // parity: app.keyboard
    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode != KeyEvent.KEYCODE_ESCAPE) return super.onKeyUp(keyCode, event)
        onBackPressedDispatcher.onBackPressed()
        return true
    }

    /** The buttons beside the screen of an e-reader are those for the volume. In the reader they turn pages as it is set there. */
    // parity: app.eink
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val isForward = event.keyCode == KeyEvent.KEYCODE_VOLUME_DOWN
        if (!isEink || !isForward && event.keyCode != KeyEvent.KEYCODE_VOLUME_UP || VendettaApp.context.model?.getOrNull()?.fullScreen != null) return super.dispatchKeyEvent(event)
        return event.action != KeyEvent.ACTION_DOWN || window.decorView.turnListPage(isForward) || super.dispatchKeyEvent(event)
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        TouchIndicators.show(window.decorView, event)
        isTurnedByButtons = false
        return super.dispatchTouchEvent(event)
    }

    private var permissionResult: CompletableDeferred<Boolean>? = null
    private val permissionLauncher = registerForActivityResult(ActivityResultContracts.RequestPermission()) { permissionResult?.complete(it) }
    /** Asks for a permission. Android answers for the user when they said no before. */
    suspend fun requestPermission(permission: String): Boolean = permissionMutex.withLock {
        val new = CompletableDeferred<Boolean>().also { permissionResult = it }
        permissionLauncher.launch(permission)
        new.await()
    }
    /** One question at a time. */
    private val permissionMutex = Mutex()

    override fun onStart() {
        super.onStart()
        FrameMeter.isAway = false
        setAppInForeground(true)
        AppLock.entered()
    }
    override fun onStop() {
        super.onStop()
        FrameMeter.isAway = true
        setAppInForeground(false)
        AppLock.left()
        val model = VendettaApp.context.model ?: return
        // Before the settings are known, it would end what is planned.
        Notifications.schedule()
        model.getOrNull()?.saveOpenChapter()
    }
    override fun onResume() {
        super.onResume()
        current = this
        lifecycleScope.launch { BrowserSignIn.cancelIfAbandoned() }
    }
    override fun onDestroy() {
        super.onDestroy()
        // The app may live on without it, but the reader is done.
        if (isFinishing) VendettaApp.context.model?.getOrNull()?.let { if (it.reader != null) it.fullScreen = null }
        permissionResult?.complete(false)
        if (current !== this) return
        current = null
        SiteCheck.cancelCurrent()
    }

    companion object {
        private const val OPENINGS = "openings"
        private const val SHEET = "sheet"
        /** What's on screen, for things that have to open on top of it. */
        var current: MainActivity? = null
            private set
    }
}

/** What holding the app's icon offers, the same as in ios/Info.plist. Not in the manifest, because there they would be in the language of the device. */
// parity: app.shortcuts
internal suspend fun updateShortcuts(app: AppModel) {
    val context = VendettaApp.context
    val tracker = app.tracker.id
    val menu = app.runInBackground { logErrors { appShortcuts(tracker) } } ?: return
    ShortcutManagerCompat.setDynamicShortcuts(context, menu.mapIndexed { index, entry ->
        val icon = when (entry.kind) {
            AppShortcutKind.READING -> R.drawable.shortcut_resume
            AppShortcutKind.LIBRARY -> R.drawable.shortcut_library
            AppShortcutKind.SEARCH -> R.drawable.shortcut_search
        }
        ShortcutInfoCompat.Builder(context, entry.link).setShortLabel(entry.title).setLongLabel(listOfNotNull(entry.title, entry.subtitle).joinToString(" · "))
            .setIcon(IconCompat.createWithResource(context, icon)).setRank(index).setIntent(Intent(Intent.ACTION_VIEW, entry.link.toUri(), context, MainActivity::class.java)).build()
    })
}

@Composable
private fun RootView() {
    val app = app
    val tracker = app.tracker
    val isDark = isSystemInDarkTheme()
    val palette = rememberPalette(tracker, isDark)
    LaunchedEffect(Texts.language) {
        app.languageChanged()
        updateShortcuts(app)
        Notifications.updateChannelName()
        DownloadService.updateChannelName()
    }
    // A lock or a category that hides something counts at once.
    LaunchedEffect(app) {
        snapshotFlow { listOf(app.tracker.id, AppSettings.revision, app.library?.revision, app.historyRevision) }.collectLatest { updateShortcuts(app) }
    }
    SystemBars(palette.isDark, statusIsDark = statusBars.lastOrNull()?.isDark?.takeIf { app.sheet == null } ?: palette.isDark)
    // The next start begins in the brightness of this theme. Older versions only know that of the device.
    LaunchedEffect(palette.isDark) { if (Build.VERSION.SDK_INT >= 31) MainActivity.current?.splashScreen?.setSplashScreenTheme(if (palette.isDark) R.style.App_Dark else R.style.App_Light) }
    EinkTextSize()
    val (isShown, isLogged) = AppSettings.options.run { showsFrames to (LogOption.FRAMES in logOptions) }
    LaunchedEffect(isShown, isLogged) { FrameMeter.set(isShown, isLogged) }
    val overlay = rememberSheetPerformer()
    Themed(palette) { CompositionLocalProvider(LocalActionHandler provides overlay) {
        Surface(Modifier.fillMaxSize().nestedScroll(EinkScrolling)) {
            // The next tracker fades in over the last one, each with its own colors.
            AnimatedContent(tracker, Modifier.fillMaxSize(), transitionSpec = {
                if (app.sheet != null) EnterTransition.None togetherWith ExitTransition.None else fadeIn(tween(250)) togetherWith fadeOut(tween(1, delayMillis = 250))
            }, contentKey = { it.id }) { shown ->
                Themed(rememberPalette(shown, isDark)) { Surface(Modifier.fillMaxSize()) { TrackerView(shown) } }
            }
            AnimatedContent(app.fullScreen, Modifier.fillMaxSize(), transitionSpec = { fadeIn() togetherWith fadeOut() }) { screen ->
                // Without the empty input, taps next to an error would reach what is below.
                Box(Modifier.fillMaxSize().then(if (screen == null) Modifier else Modifier.pointerInput(Unit) {})) { screen?.invoke() }
            }
            // Above the reader, which can lead to sources. Empty, it is as large. Otherwise what closes shrinks with it, and menus inside open in the wrong place.
            AnimatedContent(app.sheet, Modifier.fillMaxSize(), transitionSpec = { slideInVertically { it / 8 } + fadeIn() togetherWith slideOutVertically { it / 8 } + fadeOut() }) { sheet ->
                if (sheet == null) return@AnimatedContent Spacer(Modifier.fillMaxSize())
                BackHandler(onBack = app::closeSheet)
                SheetView(sheet, app::closeSheet)
            }
            // The reader has its own.
            if ((app.fullScreen == null || app.sheet != null) && app.openSheets.isEmpty()) {
                UndoBar(app)
            }
        }
        LifecycleResumeEffect(app) {
            BackupFolder.createBackupIfDue(app)
            app.downloads.run("the app was opened")
            onPauseOrDispose {}
        }
        app.library?.let { library ->
            val refreshes = tracker.account != null && AppSettings.options.refreshesLibrary
            LifecycleResumeEffect(library, refreshes) {
                if (refreshes) app.scope.launch { library.refresh() }
                onPauseOrDispose {}
            }
            ErrorDialog(library.actionError) { library.actionError = null }
        }
        SeriesMenuSheets(app)
        AnimatedVisibility(app.isStarting, enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize(), Alignment.Center) {
                Box(Modifier.background(palette.card, RoundedCornerShape(20.dp)).padding(24.dp)) { CircularProgressIndicator(color = palette.text) }
            }
        }
        ErrorDialog(app.startError) { app.startError = null }
        ErrorDialog(Problems.open) { Problems.open = null }
        SiteCheck.visiblePage?.let { SiteCheckScreen(it) }
        SourceWebsite.visibleUrl?.let { SourceWebsiteScreen(it) }
        Demo.website?.let { WebsiteScreen(it) }
        val isCovered = AppSettings.options.hidesInAppSwitcher
        LaunchedEffect(isCovered) { MainActivity.current?.let { AppLock.setCovered(it, isCovered) } }
        // Dialogs would be above the lock.
        if (AppLock.isLocked) LockView() else {
            StartupPrompts(app)
            MissingLockDialog()
        }
    } }
}
