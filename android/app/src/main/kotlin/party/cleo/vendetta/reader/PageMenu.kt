package party.cleo.vendetta.reader

import android.graphics.Bitmap
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.defaultEraseArea
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.rememberSharing

/** The menu that a long press on a page opens. */
// parity: reader.page-menu
@Composable
fun PageMenu(model: ReaderModel) {
    val app = app
    val sharing = rememberSharing()
    var imageToRead by remember { mutableStateOf<Bitmap?>(null) }
    imageToRead?.let { PageText(it) { imageToRead = null } }
    val page = model.menuPage ?: return
    Sheet({ model.menuPage = null }) { close ->
        val share = { action: suspend (SharedImage) -> Unit ->
            close()
            app.scope.launch { failure { action(SharedImage(model.loader.originalData(page), model.fileName(page), model.item.title)) }?.let { sharing.error = it } }
            Unit
        }
        SheetBar(T.reader.page(page.index + 1), trailing = { BarTextButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                row { ButtonRow(T.android.share, R.drawable.ic_share) { share(sharing::share) } }
                row { ButtonRow(T.common.save, R.drawable.ic_download) { share(sharing::save) } }
                row { ButtonRow(T.common.copy, R.drawable.ic_content_copy) {
                    share {
                        sharing.copy(it)
                        model.showCopiedNotice()
                    }
                } }
                row {
                    ButtonRow(T.reader.cutOut, R.drawable.ic_crop) {
                        close()
                        app.scope.launch { sharing.error = failure { model.startCrop(page) } }
                    }
                }
                // parity: reader.text
                row {
                    ButtonRow(T.reader.selectText2, R.drawable.ic_document_scanner) {
                        close()
                        app.scope.launch { sharing.error = failure { imageToRead = model.loader.visibleCrop(page, model.visibleCenter(page)) } }
                    }
                }
                // parity: reader.favorite-pages
                row {
                    val isFavorite = model.favorite(page) != null
                    ButtonRow(if (isFavorite) T.reader.removeFromFavoritePages else T.reader.addToFavoritePages, if (isFavorite) R.drawable.ic_heart_minus else R.drawable.ic_favorite) {
                        close()
                        app.scope.launch { model.toggleFavorite(page) }
                    }
                }
                row {
                    ButtonRow(T.reader.useAsCover, R.drawable.ic_image) {
                        close()
                        app.scope.launch { sharing.error = failure { model.useAsCover(page) } }
                    }
                }
                row {
                    ButtonRow(T.reader.hideEverywhere, R.drawable.ic_visibility_off) {
                        close()
                        val area = defaultEraseArea(page.heightRatio?.toDouble(), model.visibleCenter(page))
                        app.scope.launch { sharing.error = failure { model.selectArea(page, PageRegion.WHOLE, area) } }
                    }
                }
                row {
                    ButtonRow(T.reader.hideOnlyHere, R.drawable.ic_scan_delete) {
                        close()
                        model.skipPages(listOf(page))
                    }
                }
                if (page.erasedHashes.isNotEmpty()) row {
                    ButtonRow(T.reader.showWhatWasHidden, R.drawable.ic_visibility) {
                        close()
                        model.unhide(page.erasedHashes)
                    }
                }
                row {
                    ButtonRow(T.reader.loadAgain, R.drawable.ic_refresh) {
                        close()
                        model.reloadPage(page)
                    }
                }
            }
        }
    }
}
