package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R

/** Only the top of the padding counts: what spins stays below the bar. */
@Composable
fun Refreshing(refresh: suspend () -> Unit, padding: PaddingValues, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val state = rememberPullToRefreshState()
    var isBusy by remember { mutableStateOf(false) }
    val start = {
        scope.launch {
            isBusy = true
            try { refresh() } finally { isBusy = false }
        }
        Unit
    }
    PullToRefreshBox(isBusy, start, Modifier.fillMaxSize(), state, indicator = {
        if (isEink) {
            if (isBusy || state.distanceFraction >= 1) Box(
                Modifier.align(Alignment.TopCenter).padding(top = padding.calculateTopPadding() + 8.dp).size(40.dp).background(palette.background, CircleShape).edged(CircleShape), Alignment.Center,
            ) { Symbol(R.drawable.ic_refresh) }
        } else PullToRefreshDefaults.Indicator(
            state, isBusy, Modifier.align(Alignment.TopCenter).layout { indicator, room ->
                val placed = indicator.measure(room)
                layout(placed.width, placed.height) { placed.place(0, padding.calculateTopPadding().roundToPx()) }
            }, containerColor = palette.fill, color = palette.text,
        )
    }) {
        val most = with(LocalDensity.current) { PullToRefreshDefaults.PositionalThreshold.toPx() }
        val pulled = remember(state, most) { { state.distanceFraction * most } }
        CompositionLocalProvider(LocalPullOffset provides pulled) { Box(Modifier.nestedScroll(EinkTop), propagateMinConstraints = true) { content() } }
    }
}

/** How far the page is pulled down, in pixels. Read late, because it changes with every step. */
val LocalPullOffset = staticCompositionLocalOf { { 0f } }

/** What the bar takes at the top of a page with a header, with the gap below it. */
val barHeight @Composable get() = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 68.dp
