package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.T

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
    /** In the colour that the theme has for bars. Those of a tracker are. */
    isColored: Boolean = isRoot,
    content: @Composable (PaddingValues) -> Unit,
) {
    val behavior = TopAppBarDefaults.pinnedScrollBehavior()
    val bar = palette.bar.takeIf { isColored }
    val back = bar ?: if (palette.style.hasGlow) Color.Transparent else palette.background
    val front = if (bar == null) palette.text else palette.onBar
    val colors = TopAppBarDefaults.topAppBarColors(back, back, front, front, front)
    if (bar != null) StatusBar(isDark = bar.luminance() < 0.5f)
    Scaffold(
        Modifier.fillMaxSize().page(palette),
        topBar = {
            Column(Modifier.page(palette)) {
                CompositionLocalProvider(LocalIsOnBar provides (bar != null)) { TopAppBar({ Text(title, style = Fonts.title3.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis) }, navigationIcon = leading, actions = actions, colors = colors, scrollBehavior = behavior) }
                Column(Modifier.windowInsetsPadding(sides).padding(top = if (bar != null && below != null) 10.dp else 0.dp)) { below?.invoke() }
            }
        },
        bottomBar = bottom,
        containerColor = if (palette.style.hasGlow) Color.Transparent else palette.background,
    ) { padding ->
        val list: @Composable () -> Unit = { Box(Modifier.nestedScroll(behavior.nestedScrollConnection)) { content(padding) } }
        if (refresh == null) list() else Refreshing(refresh, padding, list)
    }
}

/** Whether it stands on a bar in a colour of its own. */
private val LocalIsOnBar = staticCompositionLocalOf { false }

@Composable
fun BackButton() {
    val back = LocalBack.current
    IconAction(T.android.back, R.drawable.ic_arrow_back, onClick = back)
}

@Composable
fun IconAction(label: String, @DrawableRes icon: Int, enabled: Boolean = true, onClick: () -> Unit) =
    IconButton(onClick, enabled = enabled) { Symbol(icon, label) }

@Composable
fun BarButton(text: String, enabled: Boolean = true, onClick: () -> Unit) =
    TextButton(onClick, enabled = enabled) { Text(text, style = Fonts.subheadline.semibold, color = if (LocalIsOnBar.current) palette.onBar.copy(alpha = if (enabled) 1f else 0.5f) else if (enabled) palette.link else palette.muted) }

/** An action in a screen's bar that opens a menu. */
@Composable
fun MenuAction(label: String, @DrawableRes icon: Int, content: @Composable MenuScope.() -> Unit) = Menu(content) { open -> IconAction(label, icon, onClick = open) }

/** What a notch and the system's buttons take when the phone is on its side. */
val sides @Composable get() = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)

/** A phone on its side, where bars should leave some room. */
val isLow @Composable get() = LocalConfiguration.current.screenHeightDp < 480

/** Screens on which something of its own is behind the status bar, and whether that is dark. The last one counts. */
val statusBars = mutableStateListOf<Pair<Any, Boolean>>()

@Composable
fun StatusBar(isDark: Boolean) = DisposableEffect(isDark) {
    val own = Any() to isDark
    statusBars += own
    onDispose { statusBars -= own }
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
        bars.isAppearanceLightNavigationBars = !isDark
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (isHidden) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
        onDispose {
            bars.isAppearanceLightStatusBars = statusBefore
            bars.isAppearanceLightNavigationBars = navigationBefore
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
    }
}
