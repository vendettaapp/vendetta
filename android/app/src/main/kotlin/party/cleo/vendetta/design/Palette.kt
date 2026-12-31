package party.cleo.vendetta.design

import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.LocalOverscrollFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RippleConfiguration
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.core.Appearance
import party.cleo.vendetta.core.ControlLook
import party.cleo.vendetta.core.DynamicColors
import party.cleo.vendetta.core.HeadingLook
import party.cleo.vendetta.core.PanelLook
import party.cleo.vendetta.core.Style
import party.cleo.vendetta.core.ThemeVariant
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.core.einkAppearance
import party.cleo.vendetta.core.resolveAppearance
import party.cleo.vendetta.core.resolveStyle
import party.cleo.vendetta.core.styles
import party.cleo.vendetta.core.themeColor
import party.cleo.vendetta.settings.AppSettings

/** A tracker's colors and shapes, resolved for the current appearance. */
// parity: app.themes
@Immutable
data class Palette(
    private val colors: Map<String, Color> = emptyMap(),
    val isDark: Boolean = false,
    val cornerRadius: Dp = 10.dp,
    /** Width divided by height. */
    val coverAspect: Float = 2f / 3,
    /** Colors for genres, by name. Empty when they aren't shown. */
    val genres: Map<String, Color> = emptyMap(),
    /** How components are drawn, whatever their colors. */
    // parity: page.styles
    val style: Style = DEFAULT_STYLE,
) {
    fun colorNamed(name: String?) = name?.let(colors::get)

    fun statusColor(status: TrackingStatus) = requiredColor(
        when (status) {
            TrackingStatus.READING, TrackingStatus.REREADING -> "reading"
            TrackingStatus.COMPLETED -> "completed"
            TrackingStatus.ON_HOLD -> "onHold"
            TrackingStatus.DROPPED -> "dropped"
            TrackingStatus.PLANNED -> "planned"
        },
    )
    /** The core has filled up what a theme leaves out. Only where no tracker is on screen, there is no theme at all. */
    private fun requiredColor(name: String) = colors[name] ?: color(themeColor(ThemeVariant("", "", isDark, emptyMap()), name)) ?: Color.Gray

    /** For a section that asks for another style than its page. */
    fun withStyle(style: String?): Palette {
        if (isEink) return this
        val other = Styles[style ?: return this] ?: return this
        return if (style == this.style.id) this else styled.getOrPut(style) { copy(style = other) }
    }
    private val styled = HashMap<String, Palette>()
    /** Buttons, chips and whatever else is tapped. */
    val control: Shape = when (style.controls) {
        ControlLook.CAPSULE -> CircleShape
        ControlLook.SQUARE -> RoundedCornerShape(minOf(cornerRadius, 8.dp))
    }
    /** Boxes around things that belong together. */
    val panel: Shape = RoundedCornerShape(if (style.panel == PanelLook.OUTLINED) cornerRadius else cornerRadius * 1.5f)

    /** Above the parts of a page and of the user's own lists. */
    val heading = when (style.heading) {
        HeadingLook.DEFAULT -> Fonts.title3.bold
        HeadingLook.LARGE -> Fonts.title2.bold
        HeadingLook.STRIP -> Fonts.headline
    }

    /** The room inside a box. Without a box to see, what is in it stands in line with the headings. */
    fun inset(size: Dp, isTinted: Boolean = false) = if (style.panel == PanelLook.PLAIN && !isTinted) PaddingValues(vertical = size / 2) else PaddingValues(size)

    val background = requiredColor("background")
    val card = requiredColor("card")
    val fill = requiredColor("fill")
    /** Behind the rows of a list. */
    val group = colorNamed("group") ?: card
    val border = requiredColor("border")
    val text = requiredColor("text")
    val muted = requiredColor("mutedText")
    val primary = requiredColor("primary")
    /** The accent where it is drawn on the background, such as for checkmarks and bars. `primary` is for what stands behind text. */
    // parity: app.contrast
    val mark = requiredColor("mark")
    val onMark = requiredColor("onMark")
    val onPrimary = requiredColor("onPrimary")
    val link = requiredColor("link")
    val star = requiredColor("star")
    val destructive = requiredColor("destructive")
    /** Behind one of several that was picked, and the text on it. A test in the core's published.rs measures both. */
    val selected = if (style.isTinted) primary.faded(0.1f) else primary
    val onSelected = if (style.isTinted) link else onPrimary
    /** Behind the top of a tab's first page, for trackers that want something there. */
    val bar = colors["bar"]
    val onBar = requiredColor("onBar")
    /** Behind sheets, questions and menus. Nothing shows through, and it stands out from the background. */
    val sheet = card.compositeOver(background)

    /** For what is on a sheet, whose groups have to differ from it. */
    val onSheet by lazy {
        val fill = fill.compositeOver(sheet)
        val lighter = text.faded(0.12f).compositeOver(fill)
        val own = if (isDark) mapOf("card" to fill, "fill" to lighter, "group" to if (fill == sheet) lighter else fill)
        else mapOf("card" to background, "group" to if (group == this.fill) fill else background)
        // Boxes would lose their edge where a theme draws it in the color of the group.
        val edge = if (border == this.fill) mapOf("border" to lighter) else emptyMap()
        copy(colors = colors + own + edge + ("background" to sheet))
    }

    fun rank(position: Int) = colors["rank$position"] ?: Color.Black.faded(0.65f)

    companion object {
        /** For what is black whatever the tracker looks like, such as around pictures. */
        fun plain(isDark: Boolean) = if (isEink) Eink else if (isDark) Dark else Light
        private val Eink by derivedStateOf { einkAppearance(null, AppSettings.options).resolved() }
        private val Dark by lazy { Palette(isDark = true) }
        private val Light by lazy { Palette() }

        fun forTracker(tracker: Tracker, systemIsDark: Boolean): Palette {
            // parity: app.phone-colors
            val phone = if (AppSettings.options.usesDynamicColors && Build.VERSION.SDK_INT >= 31) DynamicColors(dynamicColors(false), dynamicColors(true)) else null
            return resolveAppearance(tracker, AppSettings.options, systemIsDark, phone).resolved()
        }
        private fun Appearance.resolved() = Palette(colors.readable(), isDark, cornerRadius.dp, coverAspect.toFloat(), genres.readable(), style)

        /** What the wallpaper has nothing for, such as the colors of a status, stays the tracker's. */
        @RequiresApi(31)
        private fun dynamicColors(isDark: Boolean): Map<String, String> {
            val phone = if (isDark) dynamicDarkColorScheme(VendettaApp.context) else dynamicLightColorScheme(VendettaApp.context)
            return mapOf(
                "background" to phone.surface, "card" to phone.surfaceContainer, "fill" to phone.surfaceContainerHighest, "border" to phone.outlineVariant,
                "text" to phone.onSurface, "mutedText" to phone.onSurfaceVariant, "primary" to phone.primary, "onPrimary" to phone.onPrimary, "link" to phone.primary,
                "bar" to phone.surfaceContainer, "onBar" to phone.onSurface,
            ).mapValues { (_, color) -> "#%06x".format(color.toArgb() and 0xffffff) }
        }

        private fun Map<String, String>.readable() = mapNotNull { (name, hex) -> color(hex)?.let { name to it } }.toMap()
    }
}

private val Styles by lazy { styles().associateBy { it.id } }
private val DEFAULT_STYLE by lazy { resolveStyle(emptyList()) }

val LocalPalette = staticCompositionLocalOf { Palette.plain(isDark = false) }
val palette: Palette @Composable @ReadOnlyComposable get() = LocalPalette.current

/** Material marks what a keyboard is at so softly that it is hard to find. */
private val visibleFocusRipple = RippleConfiguration(rippleAlpha = RippleAlpha(draggedAlpha = 0.16f, focusedAlpha = 0.3f, hoveredAlpha = 0.08f, pressedAlpha = 0.1f))

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Themed(palette: Palette, content: @Composable () -> Unit) {
    val base = if (palette.isDark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        // Material also uses it for the text of buttons.
        primary = palette.mark, onPrimary = palette.onMark,
        primaryContainer = palette.primary, onPrimaryContainer = palette.onPrimary,
        secondary = palette.muted, onSecondary = palette.background,
        secondaryContainer = palette.fill, onSecondaryContainer = palette.text,
        tertiary = palette.link, onTertiary = palette.background,
        background = palette.background, onBackground = palette.text,
        surface = palette.background, onSurface = palette.text,
        surfaceVariant = palette.fill, onSurfaceVariant = palette.muted,
        surfaceTint = Color.Transparent,
        surfaceContainerLowest = palette.background, surfaceContainerLow = palette.card, surfaceContainer = palette.card,
        surfaceContainerHigh = palette.card, surfaceContainerHighest = palette.fill,
        outline = palette.muted.faded(0.6f), outlineVariant = palette.border,
        error = palette.destructive,
    )
    MaterialTheme(scheme) {
        CompositionLocalProvider(LocalPalette provides palette, LocalOverscrollFactory provides if (isEink) null else LocalOverscrollFactory.current, LocalContentColor provides palette.text, LocalTextStyle provides Fonts.body, LocalIndication provides RippleWithFocus(ripple()), LocalRippleConfiguration provides visibleFocusRipple.takeIf { !isEink }, content = content)
    }
}

/** The one that a screen of a tracker has. */
@Composable
fun rememberPalette(tracker: Tracker, isDark: Boolean) = remember(tracker, isDark, AppSettings.revision) { Palette.forTracker(tracker, isDark) }

/** Draws one part of a screen in a style of its own. */
@Composable
fun Styled(palette: Palette, content: @Composable () -> Unit) = CompositionLocalProvider(LocalPalette provides palette, content = content)
