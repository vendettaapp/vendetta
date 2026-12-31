package party.cleo.vendetta.reader

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.IntSize
import kotlin.math.max
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PartialMatch
import party.cleo.vendetta.core.PageLoadStage
import party.cleo.vendetta.core.PagePiece
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.WidePageChoice
import party.cleo.vendetta.core.PageImage
import party.cleo.vendetta.core.PageGap
import party.cleo.vendetta.core.ImageHash
import party.cleo.vendetta.core.PagePanel
import party.cleo.vendetta.core.PageLocation
import party.cleo.vendetta.core.defaultHeightRatio

/** A page of a chapter. */
@Stable
class ReaderPage(
    val chapter: String,
    /** The index among all pages of the chapter. Saved positions and marks use it. It is final once the page is decided. */
    var sourceIndex: Int,
    /** The file name in the page cache, or the path of a downloaded page. */
    val cacheName: String,
    /** Null for downloaded pages. */
    var url: String? = null,
    /** The app loads the image itself, without the source's code. */
    val isDirect: Boolean = false,
    /** The parts of images that the page is joined from. Empty for a page that is an image of its own. */
    val pieces: List<Pair<ReaderPage, PagePiece>> = emptyList(),
) {
    constructor(chapter: String, sourceIndex: Int, page: PageImage) : this(chapter, sourceIndex, page.cacheName, page.url, page.isDirect)

    /** The same page without the state of the reader. */
    fun copy(): ReaderPage = ReaderPage(chapter, sourceIndex, cacheName, url, isDirect, pieces.map { (image, piece) -> image.copy() to piece })
    /** Whether the page comes from a source and not from a download. */
    val isFromSource get() = url != null || pieces.any { (image, _) -> image.url != null }
    /** It isn't known yet whether the image is a page, so it isn't shown. */
    var isUndecided = false
    /** The index among the visible pages. */
    var index by mutableIntStateOf(sourceIndex)
    /** The `eraserRevision` that this page was last checked with. */
    var checkedRevision = 0
    /** The name of the copy without hidden parts. Null if the page has none. */
    var erasedCopyName by mutableStateOf<String?>(null)
    /** Nothing is left of the page after erasing, so it is left out. */
    var isEmpty = false
    /** The user hid the page in this chapter. */
    var isSkipped = false
    val isVisible get() = !isEmpty && !isSkipped
    /** The hidden parts that were found on this page. */
    var erasedHashes by mutableStateOf(emptyList<ImageHash>())
    /** Hidden parts that are cut off at the edge of a neighboring page. */
    var neighborPartialMatches = emptyList<PartialMatch>()
    /** In pixels. Read from the file first, and exact once the page was decoded. */
    var size by mutableStateOf<IntSize?>(null)
    /** Whether one drawing spans both halves of a wide page. Null if that wasn't checked. */
    var isDoubleSpread by mutableStateOf<Boolean?>(null)
    /** The empty rows between panels. Null before the page was analyzed. */
    var gaps: List<PageGap>? = null
    /** In reading order. Empty if the page is read as a whole. */
    var panels by mutableStateOf(emptyList<PagePanel>())
    /** The decoded image was visible. */
    var isLoaded by mutableStateOf(false)
    /** The share of the image that is downloaded. 0 if the server doesn't tell the size. */
    var progress by mutableFloatStateOf(0f)
    /** What the page is waiting for, as long as it isn't visible. */
    var stage by mutableStateOf(PageLoadStage.QUEUED)
    /** How the user wants to see this wide page. Null if it follows the setting for all of them. */
    var widePageChoice by mutableStateOf<WidePageChoice?>(null)
    /** The error to show, once some retries have failed. */
    var error by mutableStateOf<CoreException?>(null)
    /** Only this page can't be had, so reading goes on without it. */
    var isMissing by mutableStateOf(false)
    /** Nothing more is expected of the page. */
    val isSettled get() = isLoaded || isMissing && error != null
    /** The chapter was closed, so pending work for this page is pointless. */
    var isDiscarded = false
    /** Changes when the page is loaded again. */
    var reloadToken by mutableIntStateOf(0)
    val heightRatio get() = size?.let { it.height.toFloat() / max(it.width, 1) }
    /** The ratio of a region, with the region and the ratio of the page that it was computed from. A cache, as long strips need it very often. */
    private var regionRatio: Triple<PageRegion, Float, Float>? = null
    /** The height ratio of a region, or the default if the size of the page isn't known yet. */
    fun heightRatio(region: PageRegion): Float {
        val pageRatio = heightRatio ?: return DEFAULT_HEIGHT_RATIO
        if (region == PageRegion.WHOLE) return pageRatio
        regionRatio?.let { (cachedRegion, cachedPageRatio, ratio) -> if (cachedRegion == region && cachedPageRatio == pageRatio) return ratio }
        return region.heightRatio(pageRatio.toDouble()).toFloat().also { regionRatio = Triple(region, pageRatio, it) }
    }
    val location get() = PageLocation(chapter, index.toUInt())
}

val DEFAULT_HEIGHT_RATIO = defaultHeightRatio().toFloat()
