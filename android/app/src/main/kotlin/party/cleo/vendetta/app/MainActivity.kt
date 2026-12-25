package party.cleo.vendetta.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.tween
import androidx.activity.compose.BackHandler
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import party.cleo.vendetta.R
import party.cleo.vendetta.components.SeriesMenuSheets
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.SystemBars
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.UndoBar
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.statusBars
import party.cleo.vendetta.downloads.DownloadService
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.BackupFolder
import party.cleo.vendetta.settings.Greetings
import party.cleo.vendetta.settings.LockView
import party.cleo.vendetta.settings.Notifications
import party.cleo.vendetta.sources.CheckScreen
import party.cleo.vendetta.sources.SiteCheck

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        current = this
        enableEdgeToEdge()
        // Not again when Android brings back what it had closed.
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) onNewIntent(intent)
        lifecycleScope.launch { VendettaApp.context.start() }
        // Until it is there, the window looks as it did when it opened.
        setContent {
            VendettaApp.context.model?.fold(
                { key(it) { CompositionLocalProvider(LocalApp provides it) { RootView() } } },
                { FailedView((it as? CoreException)?.detail ?: it.toString()) },
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        lifecycleScope.launch {
            VendettaApp.context.start().onSuccess { app ->
                Notifications.opened(intent, app)
                intent.getStringExtra("shortcut")?.let(app::openShortcut)
            }
        }
    }

    private var answer: CompletableDeferred<Boolean>? = null
    private val question = registerForActivityResult(ActivityResultContracts.RequestPermission()) { answer?.complete(it) }
    /** Asks for a permission. Android answers for the reader when they said no before. */
    suspend fun allow(permission: String): Boolean = asking.withLock {
        val new = CompletableDeferred<Boolean>().also { answer = it }
        question.launch(permission)
        new.await()
    }
    /** One question at a time. */
    private val asking = Mutex()

    override fun onStart() {
        super.onStart()
        AppLock.entered()
    }
    override fun onStop() {
        super.onStop()
        AppLock.left()
        // Before the settings are known, it would end what is planned.
        if (VendettaApp.context.model != null) Notifications.schedule()
    }
    override fun onResume() {
        super.onResume()
        current = this
        lifecycleScope.launch { BrowserSignIn.returned() }
    }
    override fun onDestroy() {
        super.onDestroy()
        answer?.complete(false)
        if (current !== this) return
        current = null
        SiteCheck.giveUp()
    }

    companion object {
        /** What's on screen, for things that have to open on top of it. */
        var current: MainActivity? = null
            private set
    }
}

/** What holding the app's icon offers, the same as in ios/Info.plist. Not in the manifest, because there they would be in the language of the device. */
// parity: app.shortcuts
internal fun offerShortcuts() {
    val context = VendettaApp.context
    ShortcutManagerCompat.setDynamicShortcuts(context, listOf(
        Triple("resume", T.lists.continueReading, R.drawable.shortcut_resume), Triple("library", T.tabBar.library, R.drawable.shortcut_library), Triple("search", T.tabBar.search, R.drawable.shortcut_search),
    ).mapIndexed { index, (name, title, icon) ->
        ShortcutInfoCompat.Builder(context, name).setShortLabel(title).setIcon(IconCompat.createWithResource(context, icon)).setRank(index)
            .setIntent(Intent(Intent.ACTION_VIEW, null, context, MainActivity::class.java).putExtra("shortcut", name)).build()
    })
}

@Composable
private fun FailedView(reason: String) = Themed(Palette(isDark = isSystemInDarkTheme())) {
    Surface(Modifier.fillMaxSize()) {
        Box(contentAlignment = Alignment.Center) { EmptyView(T.app.vendettaCantOpenItsLibrary, R.drawable.ic_error, reason) }
    }
}

@Composable
private fun RootView() {
    val app = app
    val tracker = app.tracker
    val isDark = isSystemInDarkTheme()
    val palette = Palette.of(tracker, isDark)
    LaunchedEffect(Texts.language) {
        app.languageChanged()
        offerShortcuts()
        Notifications.rename()
        DownloadService.rename()
    }
    SystemBars(palette.isDark, statusIsDark = statusBars.lastOrNull()?.second?.takeIf { app.sheet == null } ?: palette.isDark)
    Themed(palette) {
        Surface(Modifier.fillMaxSize()) {
            // The next tracker fades in over the last one, each with its own colours.
            AnimatedContent(tracker, Modifier.fillMaxSize(), transitionSpec = {
                if (app.sheet != null) EnterTransition.None togetherWith ExitTransition.None else fadeIn(tween(250)) togetherWith fadeOut(tween(1, delayMillis = 250))
            }, contentKey = { it.id }) { shown ->
                Themed(Palette.of(shown, isDark)) { Surface(Modifier.fillMaxSize()) { TrackerView(shown) } }
            }
            // Empty, it is as large. Otherwise what closes shrinks with it, and menus inside open in the wrong place.
            AnimatedContent(app.sheet, Modifier.fillMaxSize(), transitionSpec = { slideInVertically { it / 8 } + fadeIn() togetherWith slideOutVertically { it / 8 } + fadeOut() }) { sheet ->
                if (sheet == null) return@AnimatedContent Spacer(Modifier.fillMaxSize())
                BackHandler(onBack = app::closeSheet)
                SheetView(sheet, app::closeSheet)
            }
            AnimatedContent(app.fullScreen, Modifier.fillMaxSize(), transitionSpec = { fadeIn() togetherWith fadeOut() }) { screen -> Box(Modifier.fillMaxSize()) { screen?.invoke() } }
            if (app.fullScreen == null) UndoBar(app)
        }
        LifecycleResumeEffect(app) {
            BackupFolder.run(app)
            app.downloads.run()
            onPauseOrDispose {}
        }
        app.library?.let { library ->
            val refreshes = tracker.account != null && AppSettings.options.refreshesLibrary
            LifecycleResumeEffect(library, refreshes) {
                if (refreshes) app.scope.launch { library.refresh() }
                onPauseOrDispose {}
            }
            ErrorDialog(library.error) { library.error = null }
        }
        SeriesMenuSheets(app)
        AnimatedVisibility(app.isStarting, enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize(), Alignment.Center) {
                Box(Modifier.background(palette.card, RoundedCornerShape(20.dp)).padding(24.dp)) { CircularProgressIndicator(color = palette.text) }
            }
        }
        ErrorDialog(app.startError) { app.startError = null }
        ErrorDialog(Problems.open) { Problems.open = null }
        SiteCheck.open?.let { CheckScreen(it) }
        Demo.website?.let { WebsiteScreen(it) }
        val isCovered = AppSettings.options.coversSwitcher
        LaunchedEffect(isCovered) { MainActivity.current?.let { AppLock.cover(it, isCovered) } }
        // Dialogs would be above the lock.
        if (AppLock.isLocked) LockView() else Greetings(app)
    }
}
