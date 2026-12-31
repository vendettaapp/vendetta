package party.cleo.vendetta.reader

import android.graphics.Bitmap
import androidx.annotation.DrawableRes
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
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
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
    Sheet({ model.menuPage = null }) { closeSheet ->
        val share = { action: suspend (SharedImage) -> Unit ->
            closeSheet()
            app.scope.launch { failure { action(SharedImage(model.loader.originalData(page), model.fileName(page), model.item.title)) }?.let { sharing.error = it } }
            Unit
        }
        SheetBar(T.reader.page(page.index + 1), trailing = { BarTextButton(T.common.done, onClick = closeSheet) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            // What is needed most comes first.
            group {
                row {
                    Menu({
                        Item(T.android.share, R.drawable.ic_share) { share(sharing::share) }
                        Item(T.common.save, R.drawable.ic_download) { share(sharing::save) }
                        Item(T.common.copy, R.drawable.ic_content_copy) {
                            share {
                                sharing.copy(it)
                                model.showCopiedNotice()
                            }
                        }
                    }) { open -> MenuRow(T.reader.shareOrSave, R.drawable.ic_share, open) }
                }
                // parity: reader.favorite-pages
                row {
                    val isFavorite = model.favorite(page) != null
                    ButtonRow(if (isFavorite) T.reader.removeFromFavoritePages else T.reader.addToFavoritePages, if (isFavorite) R.drawable.ic_heart_minus else R.drawable.ic_favorite) {
                        closeSheet()
                        app.scope.launch { model.toggleFavorite(page) }
                    }
                }
                row {
                    ButtonRow(T.reader.cutOut, R.drawable.ic_crop) {
                        closeSheet()
                        app.scope.launch { sharing.error = failure { model.startCrop(page) } }
                    }
                }
                // parity: reader.text
                row {
                    ButtonRow(T.reader.selectText2, R.drawable.ic_document_scanner) {
                        closeSheet()
                        app.scope.launch { sharing.error = failure { imageToRead = model.loader.visibleCrop(page, model.visibleCenter(page)) } }
                    }
                }
                row {
                    ButtonRow(T.reader.useAsCover, R.drawable.ic_image) {
                        closeSheet()
                        app.scope.launch { sharing.error = failure { model.useAsCover(page) } }
                    }
                }
                // parity: reader.wide-page
                val widePageOptions = model.otherOptions(page)
                if (widePageOptions.isNotEmpty()) row {
                    Menu({
                        for (option in widePageOptions) {
                            val icon = when (option.region) {
                                PageRegion.LEFT -> R.drawable.ic_splitscreen_left
                                PageRegion.RIGHT -> R.drawable.ic_splitscreen_right
                                PageRegion.WHOLE, PageRegion.ROTATED, PageRegion.ROTATED_LEFT, PageRegion.STACKED_RIGHT_FIRST, PageRegion.STACKED_LEFT_FIRST -> R.drawable.ic_crop_portrait
                            }
                            Item(option.label, icon) {
                                closeSheet()
                                model.show(page, option)
                            }
                        }
                    }) { open -> MenuRow(T.reader.widePage, R.drawable.ic_splitscreen_right, open) }
                }
                // parity: reader.pages-by-hand
                if (!model.mode.isLongStrip()) row {
                    Menu({
                        if (model.canJoin(page)) Item(T.reader.joinWithNext, R.drawable.ic_vertical_align_bottom) {
                            closeSheet()
                            app.scope.launch { model.joinWithNext(page) }
                        }
                        Item(T.reader.splitThisPage, R.drawable.ic_content_cut) {
                            closeSheet()
                            app.scope.launch { sharing.error = failure { model.startSplit(page) } }
                        }
                        if (model.hasRebuiltPages(page)) Item(T.reader.showOriginalImages, R.drawable.ic_undo) {
                            closeSheet()
                            app.scope.launch { model.showOriginalImages(page) }
                        }
                        if (model.canRebuildAgain(page)) Item(T.settings.separatePages, R.drawable.ic_wand_stars) {
                            closeSheet()
                            model.rebuildAgain(page)
                        }
                    }) { open -> MenuRow(T.reader.joinOrSplit, R.drawable.ic_splitscreen, open) }
                }
                row {
                    Menu({
                        Item(T.reader.hideOnlyHere, R.drawable.ic_scan_delete) {
                            closeSheet()
                            model.skipPages(listOf(page))
                        }
                        Item(T.reader.hideEverywhere, R.drawable.ic_visibility_off) {
                            closeSheet()
                            val area = defaultEraseArea(page.heightRatio?.toDouble(), model.visibleCenter(page))
                            app.scope.launch { sharing.error = failure { model.selectArea(page, PageRegion.WHOLE, area) } }
                        }
                        if (page.erasedHashes.isNotEmpty()) Item(T.reader.showWhatWasHidden, R.drawable.ic_visibility) {
                            closeSheet()
                            model.unhide(page.erasedHashes)
                        }
                    }) { open -> MenuRow(T.common.hide, R.drawable.ic_visibility_off, open) }
                }
                row {
                    ButtonRow(T.reader.loadAgain, R.drawable.ic_refresh) {
                        closeSheet()
                        model.reloadPage(page)
                    }
                }
            }
        }
    }
}

/** A row that opens a menu. */
@Composable
private fun MenuRow(label: String, @DrawableRes icon: Int, open: () -> Unit) =
    ButtonRow(label, icon, trailing = { Symbol(R.drawable.ic_unfold_more, size = 18.dp, tint = palette.muted) }, onClick = open)
