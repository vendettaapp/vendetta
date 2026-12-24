package party.cleo.vendetta.settings

import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text

/** This run's messages, to read or pass on. */
@Composable
fun LogScreen() {
    val lines = remember { Logbook.all() }
    val context = LocalContext.current
    Screen(T.settings.log, actions = {
        if (lines.isNotEmpty()) IconAction(T.everything.share, R.drawable.ic_share) {
            context.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, lines.joinToString("\n")), null))
        }
    }) { padding ->
        if (lines.isEmpty()) return@Screen Box(Modifier.fillMaxSize(), Alignment.Center) { EmptyView(T.settings.nothingLogged, R.drawable.ic_format_list_bulleted) }
        SelectionContainer {
            LazyColumn(
                Modifier.fillMaxSize(), rememberLazyListState(lines.lastIndex), contentPadding = padding + PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) { items(lines) { Text(it, style = Fonts.caption2.copy(fontFamily = FontFamily.Monospace)) } }
        }
    }
}
