package party.cleo.vendetta.settings

import android.icu.text.MeasureFormat
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import coil3.SingletonImageLoader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.WebCookies
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.reader.PageFiles

private enum class Kept(val label: () -> String) { PAGES({ T.settings.chapterPages }), COVERS({ T.settings.covers }), ANSWERS({ T.settings.listsAndSeries }) }

// parity: settings.storage
@Composable
fun StorageScreen() {
    val app = app
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val images = SingletonImageLoader.get(context).diskCache
    /** In bytes, by row. */
    val sizes = remember { mutableStateMapOf<Kept, Long>() }
    var asks by remember { mutableStateOf(false) }
    val measure: suspend () -> Unit = {
        sizes[Kept.PAGES] = PageFiles.kept()
        sizes[Kept.COVERS] = images?.size ?: 0
        sizes[Kept.ANSWERS] = app.core.quietly { cacheSize() } ?: 0
    }
    LaunchedEffect(Unit) { measure() }
    Screen(T.settings.storage) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group(footer = T.settings.keptSoThatThingsOpen) {
                Kept.entries.forEach { kind ->
                    row {
                        FormLine {
                            Text(Texts.said(kind.label()), Modifier.weight(1f))
                            Text(sizes[kind]?.let { Texts.size(it) } ?: "…", style = Fonts.body.digits, color = palette.muted)
                            Pill(T.common.clear, enabled = (sizes[kind] ?: 0) > 0, height = 32.dp) {
                                scope.launch {
                                    withContext(Dispatchers.IO) {
                                        when (kind) {
                                            Kept.PAGES -> PageFiles.trim(0)
                                            Kept.COVERS -> images?.clear()
                                            Kept.ANSWERS -> app.core.attempt { clearCache() }
                                        }
                                    }
                                    // Those on screen are still in memory.
                                    if (kind == Kept.COVERS) SingletonImageLoader.get(context).memoryCache?.clear()
                                    measure()
                                }
                            }
                        }
                    }
                }
            }
            group {
                row {
                    ChoiceRow(
                        T.settings.keepPagesUpTo, AppSettings.options.pageLimit,
                        listOf(100uL, 250uL, 500uL, 1000uL, 2000uL, 5000uL).map { (it shl 20) to MeasureFormat.getInstance(Texts.locale, MeasureFormat.FormatWidth.SHORT).format(if (it < 1000uL) Measure(it.toInt(), MeasureUnit.MEGABYTE) else Measure(it.toInt() / 1000, MeasureUnit.GIGABYTE)) },
                    ) { new -> AppSettings.change { it.copy(pageLimit = new) } }
                }
            }
            group(footer = T.settings.cookiesAndAnsweredChecksOf) {
                row { ButtonRow(T.settings.clearWebsiteData, destructive = true) { asks = true } }
            }
        }
    }
    if (asks) Confirm(T.settings.clearWebsiteData2, button = T.common.clear, onClosed = { asks = false }) {
        WebCookies.clear()
        android.webkit.WebStorage.getInstance().deleteAllData()
    }
}
