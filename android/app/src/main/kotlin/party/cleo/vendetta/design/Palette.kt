package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.core.ControlLook
import party.cleo.vendetta.core.Corners
import party.cleo.vendetta.core.HeadingLook
import party.cleo.vendetta.core.PanelLook
import party.cleo.vendetta.core.Style
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.core.styleNamed
import party.cleo.vendetta.settings.AppSettings
import kotlin.math.abs

/** A tracker's colours and shapes, resolved for the current appearance. */
// parity: app.themes
@Immutable
data class Palette(
    private val colors: Map<String, Color> = emptyMap(),
    val isDark: Boolean = false,
    val cornerRadius: Dp = 10.dp,
    /** Width divided by height. */
    val coverAspect: Float = 2f / 3,
    /** Colours for genres, by name. Empty when they aren't shown. */
    val genres: Map<String, Color> = emptyMap(),
    /** How components are drawn, whatever their colours. */
    // parity: page.styles
    val style: Style = UsualStyle,
) {
    fun named(name: String?) = name?.let(colors::get)

    fun of(status: TrackingStatus) = when (status) {
        TrackingStatus.READING, TrackingStatus.REREADING -> named("reading") ?: link
        TrackingStatus.COMPLETED -> named("completed") ?: named("positive") ?: Color(0xff22c55e)
        TrackingStatus.ON_HOLD -> named("onHold") ?: star
        TrackingStatus.DROPPED -> named("dropped") ?: destructive
        TrackingStatus.PLANNED -> named("planned") ?: muted
    }
    /** Few themes have colours for each status, so those fall back like the marks of the library do. */
    fun color(name: String?) = named(name) ?: when (name) {
        "reading" -> of(TrackingStatus.READING)
        "completed" -> of(TrackingStatus.COMPLETED)
        "onHold" -> of(TrackingStatus.ON_HOLD)
        "dropped" -> of(TrackingStatus.DROPPED)
        "planned" -> of(TrackingStatus.PLANNED)
        else -> null
    }

    /** For a section that asks for another style than its page. */
    fun with(style: String?) = if (style == null || style == this.style.id) this else copy(style = styleNamed(listOf(style, this.style.id)))
    /** Buttons, chips and whatever else is tapped. */
    val control: Shape = when (style.controls) {
        ControlLook.CAPSULE -> CircleShape
        ControlLook.SQUARE -> RoundedCornerShape(minOf(cornerRadius, 8.dp))
    }
    /** Boxes around things that belong together. */
    val panel: Shape = RoundedCornerShape(if (style.panel == PanelLook.OUTLINED) cornerRadius else cornerRadius * 1.5f)

    /** Above the parts of a page and of the reader's own lists. */
    val heading = when (style.heading) {
        HeadingLook.USUAL -> Fonts.title3.bold
        HeadingLook.LARGE -> Fonts.title2.bold
        HeadingLook.STRIP -> Fonts.headline
    }

    /** The room inside a box. Without a box to see, what is in it stands in line with the headings. */
    fun inset(size: Dp, isTinted: Boolean = false) = if (style.panel == PanelLook.PLAIN && !isTinted) PaddingValues(vertical = size / 2) else PaddingValues(size)

    val background = colors["background"] ?: if (isDark) Color.Black else Color.White
    val card = colors["card"] ?: if (isDark) Color(0xff1c1c1e) else Color(0xfff2f2f7)
    val fill = colors["fill"] ?: if (isDark) Color(0xff2c2c2e) else Color(0xffe5e5ea)
    /** Behind the rows of a list. Some themes have cards that can hardly be told from what is behind them. */
    val group = if (listOf(card.red - background.red, card.green - background.green, card.blue - background.blue).all { abs(it) < 0.03f }) fill else card
    val border = colors["border"] ?: if (isDark) Color(0xff38383a) else Color(0xffd1d1d6)
    val text = colors["text"] ?: if (isDark) Color.White else Color.Black
    val muted = colors["mutedText"] ?: Color(0xff8e8e93)
    val primary = colors["primary"] ?: Color(0xff2563eb)
    val onPrimary = colors["onPrimary"] ?: Color.White
    val link = colors["link"] ?: if (isDark) Color(0xff60a5fa) else primary
    val star = colors["star"] ?: Color(0xfffacc15)
    val destructive = colors["destructive"] ?: Color(0xffef4444)
    /** Behind one of several that was picked, and the text on it. */
    val chosen = if (style.isTinted) primary.copy(alpha = 0.15f) else primary
    val onChosen = if (style.isTinted) link else onPrimary
    /** Behind the top of a tab's first page, for trackers that want something there. */
    val bar = colors["bar"]
    val onBar = colors["onBar"] ?: Color.White
    /** Behind sheets, questions and menus. Nothing shows through, and it stands out from the background. */
    val sheet = card.compositeOver(background)

    /** For what is on a sheet, whose groups have to differ from it. */
    val onSheet by lazy {
        val fill = fill.compositeOver(sheet)
        copy(colors = colors + mapOf("background" to sheet) + if (isDark) mapOf("card" to fill, "fill" to text.copy(alpha = 0.12f).compositeOver(fill)) else mapOf("card" to background))
    }

    fun rank(position: Int) = colors["rank$position"] ?: Color.Black.copy(alpha = 0.65f)

    companion object {
        fun of(tracker: Tracker, systemIsDark: Boolean): Palette {
            val theme = tracker.theme
            val id = tracker.themeOverride ?: if (systemIsDark) theme.dark else theme.light
            val variant = theme.variants.firstOrNull { it.id == id } ?: return Palette(isDark = systemIsDark)
            // The user's own wishes come after the tracker's.
            val options = AppSettings.options
            val colors = variant.colors.readable().toMutableMap()
            options.accent?.let(::color)?.let {
                colors["primary"] = it
                colors["link"] = it
                colors["onPrimary"] = if (it.luminance() > 0.4f) Color.Black else Color.White
            }
            if (options.blackBackground && variant.dark) colors["background"] = Color.Black
            return Palette(
                colors,
                variant.dark,
                options.corners.radius ?: theme.cornerRadius.dp,
                theme.coverAspect.toFloat(),
                if (options.showsGenreColors) options.genreColors[tracker.id].orEmpty().readable() else emptyMap(),
                styleNamed(listOf(options.style, theme.style)),
            )
        }

        private fun Map<String, String>.readable() = mapNotNull { (name, hex) -> color(hex)?.let { name to it } }.toMap()
    }
}

private val UsualStyle by lazy { styleNamed(emptyList()) }

private val Corners.radius: Dp?
    get() = when (this) {
        Corners.TRACKER -> null
        Corners.SQUARE -> 0.dp
        Corners.SMALL -> 5.dp
        Corners.LARGE -> 14.dp
    }

private val LocalPalette = staticCompositionLocalOf { Palette() }
val palette: Palette @Composable @ReadOnlyComposable get() = LocalPalette.current

@Composable
fun Themed(palette: Palette, content: @Composable () -> Unit) {
    val base = if (palette.isDark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        primary = palette.primary, onPrimary = palette.onPrimary,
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
        outline = palette.muted.copy(alpha = 0.6f), outlineVariant = palette.border,
        error = palette.destructive,
    )
    MaterialTheme(scheme) {
        CompositionLocalProvider(LocalPalette provides palette, LocalContentColor provides palette.text, LocalTextStyle provides Fonts.body, content = content)
    }
}

/** Draws one part of a screen in a style of its own. */
@Composable
fun Styled(palette: Palette, content: @Composable () -> Unit) = CompositionLocalProvider(LocalPalette provides palette, content = content)
