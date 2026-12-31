package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R

@Composable
fun Symbol(@DrawableRes id: Int, label: String? = null, modifier: Modifier = Modifier, size: Dp = 24.dp, tint: Color = LocalContentColor.current) =
    Icon(painterResource(id), label, modifier.size(size), tint)

/** Material symbols for the icon names in the plugin SDK. */
@DrawableRes
fun symbol(name: String?): Int? = when (name) {
    "home" -> R.drawable.ic_home
    "library" -> R.drawable.ic_library_books
    "history" -> R.drawable.ic_history
    "download" -> R.drawable.ic_download
    "clock" -> R.drawable.ic_schedule
    "star" -> R.drawable.ic_star_fill
    "heart" -> R.drawable.ic_favorite_fill
    "bookmark" -> R.drawable.ic_bookmark_fill
    "trophy" -> R.drawable.ic_trophy_fill
    "book" -> R.drawable.ic_book_fill
    "link" -> R.drawable.ic_link
    "share" -> R.drawable.ic_share
    "globe" -> R.drawable.ic_language
    "flame" -> R.drawable.ic_local_fire_department_fill
    "sparkles" -> R.drawable.ic_auto_awesome
    "calendar" -> R.drawable.ic_calendar_month
    "person" -> R.drawable.ic_person_fill
    "chat" -> R.drawable.ic_chat_bubble_fill
    "list" -> R.drawable.ic_format_list_bulleted
    "play" -> R.drawable.ic_play_arrow_fill
    "check" -> R.drawable.ic_check
    "warning" -> R.drawable.ic_warning_fill
    "search" -> R.drawable.ic_search
    "chart" -> R.drawable.ic_bar_chart_fill
    "thumbsUp" -> R.drawable.ic_thumb_up_fill
    "compass" -> R.drawable.ic_explore
    "crown" -> R.drawable.ic_crown_fill
    "pause" -> R.drawable.ic_pause_fill
    "seal" -> R.drawable.ic_verified_fill
    "pencil" -> R.drawable.ic_edit
    "shuffle" -> R.drawable.ic_shuffle
    "info" -> R.drawable.ic_info
    "stack" -> R.drawable.ic_stacks
    "news" -> R.drawable.ic_newspaper
    "up" -> R.drawable.ic_arrow_upward
    "down" -> R.drawable.ic_arrow_downward
    "grid" -> R.drawable.ic_grid_view
    "scale" -> R.drawable.ic_scale_fill
    "folder" -> R.drawable.ic_folder_fill
    else -> null
}

/** Material symbols for Apple's, which the core names. */
@DrawableRes
fun materialSymbol(apple: String): Int? = when (apple) {
    "book" -> R.drawable.ic_menu_book
    "arrow.up.left.and.arrow.down.right" -> R.drawable.ic_zoom_out_map
    "plus.magnifyingglass" -> R.drawable.ic_zoom_in
    "minus.magnifyingglass" -> R.drawable.ic_zoom_out
    "arrow.left.to.line" -> R.drawable.ic_keyboard_tab_rtl
    "rectangle.split.2x1" -> R.drawable.ic_view_column_2
    "arrow.left.arrow.right" -> R.drawable.ic_swap_horiz
    "book.pages" -> R.drawable.ic_import_contacts
    "book.closed" -> R.drawable.ic_book_2
    "crop" -> R.drawable.ic_crop
    "square.on.square" -> R.drawable.ic_content_copy
    "textformat.size" -> R.drawable.ic_format_size
    "arrow.down.to.line" -> R.drawable.ic_vertical_align_bottom
    "hand.tap" -> R.drawable.ic_touch_app
    "timer" -> R.drawable.ic_timer
    "arrow.right.and.line.vertical.and.arrow.left" -> R.drawable.ic_padding
    "rectangle.portrait.rotate" -> R.drawable.ic_screen_rotation
    "arrow.up.and.down" -> R.drawable.ic_height
    "arrow.down.square" -> R.drawable.ic_arrow_circle_down
    "speedometer" -> R.drawable.ic_speed
    "circle.lefthalf.filled" -> R.drawable.ic_contrast
    "rotate.right" -> R.drawable.ic_rotate_right
    "number" -> R.drawable.ic_tag
    "sun.max" -> R.drawable.ic_light_mode
    "sun.min" -> R.drawable.ic_brightness_5
    "percent" -> R.drawable.ic_percent
    "hourglass" -> R.drawable.ic_hourglass_empty
    "rectangle.righthalf.inset.filled.arrow.right" -> R.drawable.ic_start
    "eye.slash" -> R.drawable.ic_visibility_off
    "eraser" -> R.drawable.ic_ink_eraser
    "paintbrush" -> R.drawable.ic_brush
    "hand.tap.fill" -> R.drawable.ic_touch_double
    "hand.point.up.left" -> R.drawable.ic_touch_long
    "hand.pinch" -> R.drawable.ic_pinch
    "squareshape.split.3x3" -> R.drawable.ic_grid_3x3
    "wand.and.stars" -> R.drawable.ic_wand_stars
    "wand.and.rays" -> R.drawable.ic_animation
    "moon" -> R.drawable.ic_dark_mode
    "rectangle.3.group" -> R.drawable.ic_dashboard
    "moon.stars" -> R.drawable.ic_nights_stay
    "sunset" -> R.drawable.ic_wb_twilight
    "sunrise" -> R.drawable.ic_wb_sunny
    "ruler" -> R.drawable.ic_linear_scale
    "arrow.left.and.right" -> R.drawable.ic_arrow_range
    "checkmark.circle" -> R.drawable.ic_check_circle
    "moon.zzz" -> R.drawable.ic_bedtime
    "thermometer.medium" -> R.drawable.ic_thermostat
    "camera.filters" -> R.drawable.ic_filter_b_and_w
    "circle.righthalf.filled" -> R.drawable.ic_invert_colors
    "sparkles" -> R.drawable.ic_auto_awesome
    "photo" -> R.drawable.ic_image
    "square.and.arrow.down" -> R.drawable.ic_download
    "antenna.radiowaves.left.and.right" -> R.drawable.ic_cell_tower
    "forward.end" -> R.drawable.ic_skip_next
    "rectangle.split.1x2", "square.split.1x2" -> R.drawable.ic_splitscreen
    "forward" -> R.drawable.ic_fast_forward
    "line.3.horizontal.decrease" -> R.drawable.ic_filter_list
    "arrow.counterclockwise" -> R.drawable.ic_restart_alt
    "clock" -> R.drawable.ic_schedule
    "speaker.wave.2" -> R.drawable.ic_volume_up
    "scissors" -> R.drawable.ic_content_cut
    "rectangle.bottomthird.inset.filled" -> R.drawable.ic_bottom_navigation
    "list.bullet" -> R.drawable.ic_format_list_bulleted
    "square.grid.3x3" -> R.drawable.ic_apps
    "play.fill" -> R.drawable.ic_play_arrow_fill
    "slider.horizontal.3" -> R.drawable.ic_tune
    "rectangle.dashed" -> R.drawable.ic_crop_free
    "bookmark" -> R.drawable.ic_bookmark
    "heart" -> R.drawable.ic_favorite
    "bubble" -> R.drawable.ic_chat_bubble
    "square.and.arrow.up" -> R.drawable.ic_share
    "circle.lefthalf.striped.horizontal" -> R.drawable.ic_tonality
    else -> null
}
