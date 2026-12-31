package party.cleo.vendetta.series

import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.asPainter
import coil3.imageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SeriesCover
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.BehindPicture
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.SystemBars
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.download
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.rememberSharing
import party.cleo.vendetta.design.rememberZoom
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.reader.coverImage

/** All covers of a series, large, to look at, share or use. `current` is the one that shows now. */
// parity: series.covers, series.own-cover
@Composable
fun CoverViewer(tracker: Tracker, series: String, title: String, current: String?, close: () -> Unit) {
    val app = app
    val scope = rememberCoroutineScope()
    val sharing = rememberSharing()
    var covers by remember { mutableStateOf(listOfNotNull(current?.let { SeriesCover(it, null, null) })) }
    var own by remember { mutableStateOf(app.core.logErrors { customCover(tracker.id, series) }) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val pager = rememberPagerState { covers.size }
    val shown = covers.getOrNull(pager.currentPage)
    fun isUsed(cover: SeriesCover) = (own ?: current).let { it == (cover.thumbnail ?: cover.image) || it == cover.image }

    suspend fun load() {
        val problem = failure {
            val all = app.runInBackground { fetchCovers(tracker.id, series) }
            if (all.isNotEmpty()) {
                covers = all.distinctBy { it.image }
                pager.requestScrollToPage(covers.indexOfFirst(::isUsed).coerceAtLeast(0))
            }
        }
        // The one it had is still there to look at.
        if (covers.isEmpty()) error = problem
    }
    LaunchedEffect(Unit) { load() }
    // parity: series.photo-cover
    val context = LocalContext.current
    val photoPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { address ->
        if (address != null) scope.launch {
            failure {
                val picture = withContext(Dispatchers.IO) { readPhoto(context, address) }
                app.runInBackground { setCustomCoverImage(tracker.id, series, picture) }
                own = app.core.logErrors { customCover(tracker.id, series) }
                app.coversChanged()
                // The list of all covers can take a while, or not come at all.
                own?.let { picture ->
                    covers = listOf(SeriesCover(picture, null, null)) + covers.filter { !it.image.startsWith("file:") }
                    pager.requestScrollToPage(0)
                }
                load()
            }?.let { error = it }
        }
    }
    val use = { cover: String? ->
        try {
            app.core.setCustomCover(tracker.id, series, cover)
            own = cover
            app.coversChanged()
            // A picture of their own is gone once another one is used.
            if (cover == null) close() else if (!cover.startsWith("file:")) covers = covers.filter { !it.image.startsWith("file:") }
        } catch (e: CoreException) { error = e }
    }
    val take = { then: suspend (SharedImage) -> Unit ->
        if (shown != null) scope.launch { failure { then(SharedImage(download(shown.image), listOfNotNull(title, shown.label).joinToString(" "), title)) }?.let { error = it } }
        Unit
    }

    BackHandler(onBack = close)
    Themed(Palette.plain(isDark = true)) {
        SystemBars(isDark = !isEink)
        Surface(color = BehindPicture) {
            Column(Modifier.fillMaxSize().systemBarsPadding()) {
                SheetBar(title, leading = { BarIconButton(T.common.close, R.drawable.ic_close, onClick = close) }, trailing = {
                    BarIconButton(T.covers.choosePhoto, R.drawable.ic_image) { photoPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
                    BarMenuButton(T.covers.shareOrSave, R.drawable.ic_share) {
                        Item(T.android.share, R.drawable.ic_share) { take(sharing::share) }
                        Item(T.common.save, R.drawable.ic_download) { take(sharing::save) }
                    }
                })
                HorizontalPager(pager, Modifier.weight(1f), beyondViewportPageCount = 1, key = { covers[it].image }) { index ->
                    LargeCover(covers[index], isShown = index == pager.settledPage)
                }
                Column(Modifier.padding(vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
                    shown?.label?.let { Text(it, style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    if (covers.size > 1) CoverStrip(covers, pager.currentPage, ::isUsed) { scope.launch { pager.animateScrollToPage(it) } }
                    if (shown != null) {
                        val isUsed = isUsed(shown)
                        Pill(
                            if (!isUsed) T.covers.useAsCover else if (own == null) T.covers.inUse else T.covers.backToTheUsualCover,
                            Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), enabled = !isUsed || own != null, height = 44.dp,
                        ) { use(if (isUsed) null else shown.thumbnail ?: shown.image) }
                    }
                }
            }
        }
        ErrorDialog(error) { error = null }
    }
}

/** Through a file, because that is how a picture is shrunk while it is read. */
private fun readPhoto(context: Context, address: Uri): ByteArray {
    val file = File.createTempFile("photo", null, context.cacheDir)
    return try {
        (context.contentResolver.openInputStream(address) ?: throw IOException(T.android.theFileCantBeRead)).use { from -> file.outputStream().use(from::copyTo) }
        coverImage(file, 0.5)
    } finally { file.delete() }
}

@Composable
private fun CoverStrip(covers: List<SeriesCover>, current: Int, isUsed: (SeriesCover) -> Boolean, open: (Int) -> Unit) = BoxWithConstraints {
    val list = rememberLazyListState()
    val room = constraints.maxWidth
    LaunchedEffect(current, covers) {
        val width = list.layoutInfo.visibleItemsInfo.firstOrNull()?.size ?: 0
        list.animateScrollToItem(current, -(room - width) / 2)
    }
    LazyRow(
        Modifier.fillMaxWidth().heightIn(min = 72.dp), list, contentPadding = PaddingValues(horizontal = Sizes.margin),
        // Few of them stand in the middle.
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        itemsIndexed(covers, { _, cover -> cover.image }) { index, cover ->
            Box(Modifier.pressable { open(index) }.semantics {
                contentDescription = cover.label ?: T.covers.cover
                selected = index == current
            }) {
                Cover(cover.thumbnail ?: cover.image, 48.dp, Modifier.faded(if (index == current) 1f else 0.5f))
                if (isUsed(cover)) {
                    Box(Modifier.align(Alignment.TopEnd).padding(3.dp).background(palette.primary, CircleShape)) { Symbol(R.drawable.ic_check, T.covers.inUse, size = 14.dp, tint = Color.White) }
                }
            }
        }
    }
}

/** Starts with the small copy, which is often there already. */
@Composable
fun LargeCover(cover: SeriesCover, isShown: Boolean) = BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
    val context = LocalContext.current
    val zoom = rememberZoom()
    val frame = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
    var picture by remember(cover) { mutableStateOf<coil3.Image?>(null) }
    var failed by remember(cover) { mutableStateOf(false) }
    remember(frame) { zoom.layOut(frame, frame) }
    LaunchedEffect(isShown) { if (!isShown) zoom.reset() }
    LaunchedEffect(cover) {
        suspend fun load(address: String, pixels: Int) =
            (context.imageLoader.execute(ImageRequest.Builder(context).data(address).size(pixels).build()) as? SuccessResult)?.image
        picture = cover.thumbnail?.let { load(it, 800) }
        val large = load(cover.image, 2800)
        if (large != null) picture = large else failed = picture == null
    }
    ZoomFrame(zoom, Modifier.fillMaxSize().pointerInput(zoom) { detectTapGestures(onDoubleTap = zoom::toggle) }) {
        picture?.let { Image(it.asPainter(context), cover.label ?: T.covers.cover, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
    }
    if (failed) Symbol(R.drawable.ic_book, size = 44.dp, tint = palette.muted) else if (picture == null) CircularProgressIndicator(color = OnPicture, strokeWidth = 3.dp)
}
