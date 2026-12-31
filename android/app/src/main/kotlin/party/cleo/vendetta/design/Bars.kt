package party.cleo.vendetta.design

import android.os.Build
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchLog

/** A screen with its title, which stands in the bar, on a tab next to the icon of its tracker. */
@Composable
fun Screen(
    title: String,
    isRoot: Boolean = false,
    leading: @Composable () -> Unit = { BackButton() },
    actions: @Composable RowScope.() -> Unit = {},
    below: (@Composable () -> Unit)? = null,
    bottom: @Composable () -> Unit = {},
    refresh: (suspend () -> Unit)? = null,
    /** In the color that the theme has for bars. Those of a tracker are. */
    isColored: Boolean = isRoot,
    /** Has something for all of a tablet, such as covers. Forms and texts stay as wide as they are good to read. */
    isFull: Boolean = false,
    content: @Composable (PaddingValues) -> Unit,
) {
    LaunchedEffect(title) { TouchLog.screenOpened(title) }
    val behavior = TopAppBarDefaults.pinnedScrollBehavior()
    val bar = palette.bar.takeIf { isColored }
    val back = bar ?: if (palette.style.hasGlow) Color.Transparent else palette.background
    val foreground = if (bar == null) palette.text else palette.onBar
    val colors = TopAppBarDefaults.topAppBarColors(back, back, foreground, foreground, foreground)
    if (bar != null) StatusBar(bar, isDark = palette.onBar.luminance() > 0.5f)
    val margin = if (isFull) 0.dp else ((contentWidth - Sizes.readable) / 2).coerceAtLeast(0.dp)
    Scaffold(
        // Said when the screen opens, and when its title changes, as while picking.
        Modifier.fillMaxSize().page(palette).semantics { paneTitle = title },
        topBar = {
            Column(Modifier.page(palette)) {
                CompositionLocalProvider(LocalIsOnBar provides (bar != null)) { TopAppBar({ BarTitle(title, isRoot) }, navigationIcon = leading, actions = actions, colors = colors, scrollBehavior = behavior) }
                Column(Modifier.windowInsetsPadding(horizontalInsets).padding(horizontal = margin).padding(top = if (bar != null && below != null) 10.dp else 0.dp)) { below?.invoke() }
            }
        },
        bottomBar = bottom,
        containerColor = if (palette.style.hasGlow) Color.Transparent else palette.background,
    ) { padding ->
        // Above the keyboard, so that a text field at the bottom of a list stays in view.
        val list: @Composable () -> Unit = { Box(Modifier.imePadding().nestedScroll(behavior.nestedScrollConnection)) { content(if (margin > 0.dp) padding + PaddingValues(horizontal = margin) else padding) } }
        if (refresh == null) list() else Refreshing(refresh, padding, list)
    }
}

/** Titles shrink in languages where they are long, or with a large font size, before they are cut off next to the buttons. */
@Composable
private fun BarTitle(title: String, isRoot: Boolean) = LimitTextScale {
    Text(
        title, Modifier.semantics { heading() }, autoSize = TextAutoSize.StepBased(if (isRoot) 10.sp else 14.sp, Fonts.title3.fontSize), style = Fonts.title3.semibold,
        maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

/** Whether it stands on a bar in a color of its own. */
private val LocalIsOnBar = staticCompositionLocalOf { false }

@Composable
fun BackButton() {
    val back = LocalBack.current
    BarIconButton(T.android.back, R.drawable.ic_arrow_back, onClick = back)
}

@Composable
fun BarIconButton(label: String, @DrawableRes icon: Int, enabled: Boolean = true, modifier: Modifier = Modifier, onClick: () -> Unit) =
    IconButton(onClick, if (isEink) modifier.available(enabled, 0f, isSymbol = true) else modifier, enabled) { Symbol(icon, label) }

@Composable
fun BarTextButton(text: String, enabled: Boolean = true, onClick: () -> Unit) =
    TextButton(onClick, if (isEink) Modifier.available(enabled, 0.5f) else Modifier, enabled) { LimitTextScale { Text(text, style = Fonts.subheadline.semibold, maxLines = 1, color = if (LocalIsOnBar.current) palette.onBar.faded(if (enabled) 1f else 0.5f) else if (enabled) palette.link else palette.muted) } }

/** An action in a screen's bar that opens a menu. */
@Composable
fun BarMenuButton(label: String, @DrawableRes icon: Int, modifier: Modifier = Modifier, content: @Composable MenuScope.() -> Unit) = Menu(content) { open -> BarIconButton(label, icon, modifier = modifier, onClick = open) }

/** What a notch and the system's buttons take when the phone is on its side. Tabs that stand there have kept away from it already. */
val horizontalInsets @Composable get() = WindowInsets.safeDrawing.only(if (LocalIsBesideTabs.current) WindowInsetsSides.End else WindowInsetsSides.Horizontal)

/** A phone on its side, where bars should leave some room. */
val isShortScreen @Composable get() = LocalConfiguration.current.screenHeightDp < 480

/** What a screen has behind the status bar where that isn't the color of the page, and whether its symbols are light there. */
class StatusBarBack(val color: Color, val isDark: Boolean, /** A shade over a picture instead of a bar. */ val isShade: Boolean)
/** The last one counts. */
val statusBars = mutableStateListOf<StatusBarBack>()
/** Whether the symbols of the status bar are light, for what opens above and leaves them in view. */
var isStatusBarDark by mutableStateOf(false)
    private set

@Composable
fun StatusBar(color: Color, isDark: Boolean, isShade: Boolean = false) = DisposableEffect(color, isDark, isShade) {
    val own = StatusBarBack(color, isDark, isShade)
    statusBars += own
    onDispose { statusBars -= own }
}

/** The same inside a dialog that fills the screen. It has a window of its own, which knows nothing of the theme. */
@Composable
fun DialogSystemBars(isDark: Boolean) {
    val view = LocalView.current
    LaunchedEffect(isDark) {
        val window = (view.parent as? DialogWindowProvider)?.window ?: return@LaunchedEffect
        WindowCompat.getInsetsController(window, view).run {
            isAppearanceLightStatusBars = !isDark
            isAppearanceLightNavigationBars = !isDark
        }
    }
}

/** How the system's bars look for as long as this is on screen. */
@Composable
fun SystemBars(isDark: Boolean, isHidden: Boolean = false, statusIsDark: Boolean = isDark) {
    val view = LocalView.current
    val window = MainActivity.current?.window ?: return
    // Turning the device puts them back to how they were.
    DisposableEffect(isDark, statusIsDark, isHidden, LocalConfiguration.current) {
        val bars = WindowCompat.getInsetsController(window, view)
        val statusBefore = bars.isAppearanceLightStatusBars
        val navigationBefore = bars.isAppearanceLightNavigationBars
        bars.isAppearanceLightStatusBars = !statusIsDark
        isStatusBarDark = statusIsDark
        bars.isAppearanceLightNavigationBars = !isDark
        // Android 10 and later choose what is behind the buttons by themselves. Before that, `enableEdgeToEdge` follows the system instead of the theme.
        @Suppress("DEPRECATION")
        if (Build.VERSION.SDK_INT < 29) window.navigationBarColor = (if (isDark) Color(0x801B1B1B) else Color(0xE6FFFFFF)).toArgb()
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (isHidden) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
        onDispose {
            bars.isAppearanceLightStatusBars = statusBefore
            isStatusBarDark = !statusBefore
            bars.isAppearanceLightNavigationBars = navigationBefore
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
    }
    // Before Android 11 the system shows the bars again when the user returns from another app.
    val isFocused = LocalWindowInfo.current.isWindowFocused
    LaunchedEffect(isFocused) { if (isFocused && isHidden) WindowCompat.getInsetsController(window, view).hide(WindowInsetsCompat.Type.systemBars()) }
}
