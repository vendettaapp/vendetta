package party.cleo.vendetta.reader

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group
import party.cleo.vendetta.settings.AppSettings

/** Pages that are left out of every chapter, to show one of them again. */
// parity: reader.hide-page
@Composable
fun HiddenPagesScreen() {
    val app = app
    val hidden = remember(AppSettings.changes) { app.core.quietly { hiddenPages() }.orEmpty() }
    Screen(T.reader.hiddenPages) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (hidden.isEmpty()) return@LazyColumn item { EmptyView(T.reader.noHiddenPages, R.drawable.ic_visibility_off, modifier = Modifier.padding(top = 60.dp)) }
            group(footer = T.reader.pagesThatLookLikeOne) {
                hidden.forEach { page ->
                    row {
                        FormLine {
                            val image = remember(page) { BitmapFactory.decodeByteArray(page.picture, 0, page.picture.size)?.asImageBitmap() }
                            Box(Modifier.weight(1f)) {
                                if (image != null) Image(image, T.reader.hiddenPage, Modifier.widthIn(max = 160.dp).heightIn(max = 160.dp).clip(RoundedCornerShape(6.dp)), contentScale = ContentScale.Fit)
                            }
                            BarButton(T.reader.showAgain) {
                                app.core.attempt { showPageAgain(page.look) }
                                AppSettings.reload()
                            }
                        }
                    }
                }
            }
        }
    }
}
