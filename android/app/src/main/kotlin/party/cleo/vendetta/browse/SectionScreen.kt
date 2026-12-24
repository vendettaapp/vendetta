package party.cleo.vendetta.browse

import android.content.ClipboardManager
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PagePart
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.styles
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** How a section looks and the code that makes it, or without a `part` the code for a new one. */
// parity: page.code
@Composable
fun SectionScreen(tracker: Tracker, ref: PageRef, part: PagePart?, done: () -> Unit = {}) {
    val app = app
    val context = LocalContext.current
    val focus = LocalFocusManager.current
    val back = LocalBack.current
    val known = remember { part?.let { try { app.core.sectionCode(tracker.id, ref, it.id) } catch (_: CoreException) { null } }.orEmpty() }
    var text by rememberSaveable { mutableStateOf(known) }
    var style by rememberSaveable { mutableStateOf(part?.style) }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun leave() {
        app.pageChanged()
        back()
        done()
    }
    fun save(asNew: Boolean) {
        focus.clearFocus()
        isBusy = true
        app.scope.launch {
            error = failure {
                val ids = if (asNew || text != known) app.ask { setSectionCode(tracker.id, ref, part?.id?.takeUnless { asNew }, text) } else listOfNotNull(part?.id)
                ids.forEach { app.core.setPartStyle(tracker.id, ref, it, style) }
                leave()
            }
            isBusy = false
        }
    }
    Screen(part?.title ?: T.pageEditor.fromCode2, actions = {
        if (isBusy) CircularProgressIndicator(Modifier.padding(12.dp).size(24.dp), palette.muted, 3.dp)
        else BarButton(if (part == null) T.common.add else T.common.save, text.isNotEmpty() && (text != known || style != part?.style)) { save(part == null) }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize().imePadding(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group { row { ChoiceRow(T.pageEditor.style, style, listOf<Pair<String?, String>>(null to T.pageEditor.sameAsThePage) + styles().map { it.id to it.name }) { style = it } } }
            group(T.pageEditor.code, T.pageEditor.codeExplained) {
                row {
                    // The other keyboards turn quotes into curly ones.
                    BasicTextField(
                        text, { text = it }, Modifier.fillMaxWidth().height(320.dp).verticalScroll(rememberScrollState()).padding(16.dp).semantics { contentDescription = T.pageEditor.code },
                        textStyle = Fonts.footnote.copy(color = palette.text, fontFamily = FontFamily.Monospace), cursorBrush = SolidColor(palette.link),
                        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii),
                    )
                }
            }
            group {
                if (text.isEmpty()) {
                    row { ButtonRow(T.pageEditor.startWithAnExample) { text = Example } }
                    row {
                        ButtonRow(T.android.paste) {
                            context.getSystemService(ClipboardManager::class.java).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.let { text = it.toString() }
                        }
                    }
                } else row { ButtonRow(T.common.copy) { Browser.copy(context, text) } }
                if (part != null) row { ButtonRow(T.pageEditor.addAsANewSection, enabled = text.isNotEmpty() && !isBusy) { save(true) } }
            }
            if (part != null && part.hasOwnCode && part.hasOriginal) group {
                row {
                    ButtonRow(T.pageEditor.backToTheOriginal, destructive = true) {
                        try {
                            app.core.resetSectionCode(tracker.id, ref, part.id)
                            leave()
                        } catch (e: CoreException) { error = e }
                    }
                }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

private val Example = """
    {
      "sections": [
        {
          "id": "hello",
          "title": "Hello",
          "component": {
            "type": "text",
            "layout": "box",
            "icon": "sparkles",
            "text": "This came from code."
          }
        }
      ]
    }
""".trimIndent()
