package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.widget.Toast
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Notice
import party.cleo.vendetta.design.SharedPicture
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.rememberSharing

/** What a long press on a page offers. */
// parity: reader.page-menu
@Composable
fun PageMenu(model: ReaderModel) {
    val app = app
    val context = LocalContext.current
    val sharing = rememberSharing()
    var reading by remember { mutableStateOf<Bitmap?>(null) }
    var hiding by remember { mutableStateOf<ReaderPage?>(null) }
    var isTooPlain by remember { mutableStateOf(false) }
    reading?.let { PageText(it) { reading = null } }
    hiding?.let { page ->
        Confirm(
            T.reader.hideThisPageEverywhere,
            T.reader.pagesThatLookLikeIt, T.common.hide,
            onClosed = { hiding = null },
        ) { app.scope.launch { sharing.error = failure { isTooPlain = !model.hide(page) } } }
    }
    if (isTooPlain) Notice(T.reader.thisPageCantBeHidden + "\n" + T.reader.thereIsTooLittleOn) { isTooPlain = false }
    val page = model.menu ?: return
    Sheet({ model.menu = null }) { close ->
        val name = listOfNotNull(model.item.title, model.chapter(page.chapter)?.chapter?.name, "${page.index + 1}").joinToString(" ")
        val take = { then: suspend (SharedPicture) -> Unit ->
            close()
            app.scope.launch { failure { then(SharedPicture(model.store.original(page), name)) }?.let { sharing.error = it } }
            Unit
        }
        SheetBar(T.reader.page(page.index + 1), trailing = { BarButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                row { ButtonRow(T.android.share, R.drawable.ic_share) { take(sharing::share) } }
                row { ButtonRow(T.android.save, R.drawable.ic_download) { take { sharing.save(it) } } }
                row { ButtonRow(T.common.copy, R.drawable.ic_content_copy) { take(sharing::copy) } }
                // parity: reader.text
                row {
                    ButtonRow(T.reader.selectText2, R.drawable.ic_document_scanner) {
                        close()
                        app.scope.launch { sharing.error = failure { reading = model.store.piece(page, model.middle(page)) } }
                    }
                }
                row {
                    ButtonRow(T.reader.useAsCover, R.drawable.ic_image) {
                        close()
                        app.scope.launch {
                            sharing.error = failure {
                                model.useAsCover(page)
                                Toast.makeText(context, T.android.thisIsTheCoverNow, Toast.LENGTH_SHORT).show()
                            }
                        }
                    }
                }
                row {
                    ButtonRow(T.reader.hideEverywhere, R.drawable.ic_visibility_off) {
                        close()
                        hiding = page
                    }
                }
                row {
                    ButtonRow(T.reader.loadAgain, R.drawable.ic_refresh) {
                        close()
                        model.loadAgain(page)
                    }
                }
            }
        }
    }
}
