package party.cleo.vendetta.library

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.rememberFromCore
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.YearInReview
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.rememberSharing
import party.cleo.vendetta.design.semibold

/** What stands out in a year of reading, as a picture that can be shared. */
// parity: history.year-in-review
@Composable
fun YearInReviewScreen(tracker: Tracker) {
    val app = app
    val sharing = rememberSharing()
    val layer = rememberGraphicsLayer()
    // Null for the last one with enough reading.
    var year by remember { mutableStateOf<Int?>(null) }
    val review = rememberFromCore(year, app.historyRevision) { listOfNotNull(yearInReview(tracker.id, year, Dates.clock)) }?.firstOrNull()
    fun take(shown: YearInReview, then: suspend (SharedImage) -> Unit) = app.scope.launch {
        val picture = layer.toImageBitmap().asAndroidBitmap()
        val data = withContext(Dispatchers.Default) { ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray() }
        failure { then(SharedImage(data, "${T.statistics.yearInReview} ${shown.year}", T.statistics.yearInReview)) }?.tell()
    }
    Screen(T.statistics.yearInReview, actions = {
        if (review != null) BarMenuButton(T.covers.shareOrSave, R.drawable.ic_share) {
            Item(T.android.share, R.drawable.ic_share) { take(review, sharing::share) }
            Item(T.common.save, R.drawable.ic_download) { take(review, sharing::save) }
        }
    }) { padding ->
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(Sizes.margin), Alignment.TopCenter) {
            if (review != null) Column(Modifier.widthIn(max = 480.dp), Arrangement.spacedBy(Sizes.gap)) {
                YearCard(review, Modifier.clip(RoundedCornerShape(palette.cornerRadius * 2)).drawWithContent {
                    layer.record { this@drawWithContent.drawContent() }
                    drawLayer(layer)
                })
                Row {
                    review.earlierYear?.let { other -> BarTextButton("‹ $other") { year = other } }
                    Spacer(Modifier.weight(1f))
                    review.laterYear?.let { other -> BarTextButton("$other ›") { year = other } }
                }
            }
        }
    }
}

@Composable
private fun YearCard(review: YearInReview, modifier: Modifier) = Column(modifier.background(palette.sheet).padding(24.dp), Arrangement.spacedBy(20.dp)) {
    Column {
        Text(review.year.toString(), style = Fonts.largeTitle.bold.copy(fontSize = 56.sp, lineHeight = 62.sp), color = palette.primary)
        Text(T.statistics.yearInReview, style = Fonts.title3.semibold)
    }
    // Full rows only.
    review.mostRead.take(if (review.mostRead.size < 6) 3 else 6).chunked(3).forEach { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(Sizes.gap)) {
            for (place in 0..2) Box(Modifier.weight(1f)) { row.getOrNull(place)?.item?.let { Cover(it.cover, isMature = it.mature) } }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Line(T.statistics.readingTime, Dates.durationText(review.seconds))
        Line(T.library.chaptersRead, Texts.number(review.chapterCount.toInt()))
        Line(T.statistics.series, Texts.number(review.seriesCount.toInt()))
        Line(T.statistics.daysWithReading, Texts.number(review.activeDayCount.toInt()))
        Line(T.statistics.mostDaysInARow, Texts.number(review.longestStreak.toInt()))
        review.busiestMonth?.let { Line(T.statistics.busiestMonth, dayName(it, "LLLL")) }
        review.timeOfDay?.let { Line(T.statistics.favoriteTime, it) }
        if (review.genres.isNotEmpty()) Line(T.library.genres, review.genres.joinToString())
    }
    Text("Vendetta", Modifier.fillMaxWidth(), style = Fonts.footnote.semibold, color = palette.muted, textAlign = TextAlign.Center) // not translated
}

@Composable
private fun Line(name: String, value: String) = Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(Sizes.gap)) {
    Text(name, style = Fonts.subheadline, color = palette.muted)
    Text(value, Modifier.weight(1f), style = Fonts.subheadline.semibold.digits, textAlign = TextAlign.End)
}
