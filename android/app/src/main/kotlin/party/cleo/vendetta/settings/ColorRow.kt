package party.cleo.vendetta.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.components.text
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.hex
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** A few good colors, and any other by moving it there or by its number. */
@Composable
fun ColorRow(label: String, value: String, change: (String) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    val chosen = color(value) ?: palette.primary
    FormRowLayout(onClick = { isOpen = true }) {
        Text(label, Modifier.weight(1f))
        Box(Modifier.size(26.dp).background(chosen, CircleShape).border(0.5.dp, palette.border, CircleShape))
    }
    if (!isOpen) return
    var typed by remember { mutableStateOf(value) }
    AlertDialog(
        { isOpen = false },
        confirmButton = {
            TextButton({
                color(typed)?.let { change(it.hex) }
                isOpen = false
            }, enabled = color(typed) != null) { Text(T.common.done) }
        },
        dismissButton = { TextButton({ isOpen = false }) { Text(T.common.cancel) } },
        title = {
            TouchIndicators.ShowInDialog()
            Text(label, style = Fonts.title3.semibold)
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    ACCENT_COLORS.forEach { hex ->
                        Box(Modifier.size(36.dp).pressable(label = hex) { typed = hex }.background(color(hex)!!, CircleShape), Alignment.Center) {
                            if (hex == typed) Symbol(R.drawable.ic_check, T.android.selected, size = 20.dp, tint = Color.White)
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Field(typed, { typed = it.take(7) }, "#2563eb", Modifier.weight(1f))
                    Box(Modifier.size(36.dp).background(color(typed) ?: palette.fill, CircleShape).border(0.5.dp, palette.border, CircleShape))
                }
                ColorSliders(color(typed) ?: chosen) { typed = it.hex }
            }
        },
        containerColor = palette.sheet,
    )
}

/** Hue, saturation and brightness. */
@Composable
private fun ColorSliders(color: Color, change: (Color) -> Unit) {
    // Gray and black have no hue of their own, so it is kept while they are passed.
    var parts by remember { mutableStateOf(color.parts) }
    if (color.hex != parts.color.hex) parts = color.parts
    @Composable
    fun part(name: String, index: Int, most: Float, colors: List<Color>) {
        Box(contentAlignment = Alignment.Center) {
            Box(Modifier.fillMaxWidth().height(16.dp).background(Brush.horizontalGradient(colors), CircleShape))
            Slider(
                parts[index], { value: Float ->
                    parts = parts.copyOf().also { it[index] = value }
                    change(parts.color)
                }, Modifier.semantics { contentDescription = name }, valueRange = 0f..most,
                colors = SliderDefaults.colors(palette.text, Color.Transparent, Color.Transparent, Color.Transparent, Color.Transparent),
            )
        }
    }
    val (hue, saturation, value) = parts
    Column {
        part(T.android.hue, 0, 359f, (0..6).map { Color.hsv(it * 60f % 360, 1f, 1f) })
        part(T.android.saturation, 1, 1f, listOf(Color.hsv(hue, 0f, value), Color.hsv(hue, 1f, value)))
        part(T.android.brightness, 2, 1f, listOf(Color.Black, Color.hsv(hue, saturation, 1f)))
    }
}

private val Color.parts get() = FloatArray(3).also { android.graphics.Color.colorToHSV(toArgb(), it) }
val FloatArray.color get() = Color.hsv(this[0], this[1], this[2])

private val ACCENT_COLORS = listOf(
    "#ef4444", "#f97316", "#f59e0b", "#84cc16", "#22c55e", "#14b8a6", "#06b6d4", "#3b82f6", "#2563eb", "#6366f1", "#8b5cf6", "#a855f7", "#ec4899", "#f43f5e", "#9ca3af",
)
