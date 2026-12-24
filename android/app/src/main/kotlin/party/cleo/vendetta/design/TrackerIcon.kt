package party.cleo.vendetta.design

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.Dp
import party.cleo.vendetta.R

@Composable
fun TrackerIcon(path: String?, size: Dp, modifier: Modifier = Modifier) {
    val image = remember(path) { path?.let(BitmapFactory::decodeFile)?.asImageBitmap() }
    Box(modifier.size(size).clip(RoundedCornerShape(size * 0.24f)), Alignment.Center) {
        if (image != null) Image(image, null, Modifier.fillMaxSize()) else Symbol(R.drawable.ic_library_books_fill, size = size * 0.6f)
    }
}
