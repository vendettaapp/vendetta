package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.sentences
import party.cleo.vendetta.core.AccountImporterInfo
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ImportFile
import party.cleo.vendetta.core.ImportProgress
import party.cleo.vendetta.core.SignInField
import party.cleo.vendetta.core.SignInFieldKind
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** What was typed, and how far loading is. */
private class AccountImportModel(private val app: AppModel, val importer: AccountImporterInfo) {
    /** In the order of the fields. */
    val values = mutableStateListOf(*Array(importer.fields.size) { "" })
    var showsSignIn by mutableStateOf(app.core.logErrors { accountImportState(importer.id) }?.let { !it.isSignedIn && !it.canContinue } ?: true)
        private set
    var isSigningIn by mutableStateOf(false)
        private set
    var isLoading by mutableStateOf(false)
        private set
    /** Of how many, which are 0 until that is known. */
    var progress by mutableStateOf(0 to 0)
        private set
    var file by mutableStateOf<ImportFile?>(null)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    val isReady get() = !isSigningIn && values.none { it.isEmpty() }

    fun signIn() {
        isSigningIn = true
        error = null
        app.scope.launch {
            error = failure { app.core.signInForImport(importer.id, values.toList()) }
            isSigningIn = false
            if (error == null) {
                importer.fields.forEachIndexed { index, field -> if (field.isHidden) values[index] = "" }
                start()
            }
        }
    }
    fun start() {
        error = null
        progress = 0 to 0
        showsSignIn = false
        isLoading = true
    }
    fun startOver() {
        app.scope.launch {
            error = failure { app.runInBackground { forgetAccountImport(importer.id) } }
            if (error == null) showsSignIn = true
        }
    }
    /** Leaving the screen cancels it. */
    suspend fun load() {
        val observer = object : ImportProgress {
            override fun advance(loaded: UInt, total: UInt) { progress = loaded.toInt() to total.toInt() }
            override fun isCancelled() = false
        }
        val problem = failure { file = app.core.loadAccountLibrary(importer.id, observer) }
        error = problem
        // What was loaded so far is still there, so signing in again continues it.
        if (problem != null) app.core.logErrors { accountImportState(importer.id) }?.let { showsSignIn = !it.isSignedIn && (problem is CoreException.LoginRequired || !it.canContinue) }
        isLoading = false
    }
}

private val SignInField.isHidden get() = kind == SignInFieldKind.SECRET || kind == SignInFieldKind.PASSWORD

/** Loads the library of the user's account on a website or in another app, and then shows it like the backup of another app. For `done` see [ImportScreen]. */
// parity: backup.account-import
@Composable
fun AccountImport(importer: AccountImporterInfo, tracker: Tracker, done: (String, List<String>) -> Unit) {
    val app = app
    val model = kept("import:${importer.id}") { AccountImportModel(app, importer) }
    model.file?.let { return ImportScreen(it, tracker, done) }
    if (model.isLoading) {
        LaunchedEffect(Unit) { model.load() }
        val view = LocalView.current
        DisposableEffect(view) {
            view.keepScreenOn = true
            onDispose { view.keepScreenOn = false }
        }
    }
    Screen(T.`import`.fromApp(importer.name)) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (model.isLoading) progress(model)
            else if (model.showsSignIn) {
                group { row { FormRowLayout { Text(importer.explanation) } } }
                if (importer.steps.isNotEmpty() || importer.link != null) access(importer)
                item { SignIn(model) }
            } else {
                group {
                    row { ButtonRow(T.`import`.continueLoading, onClick = model::start) }
                    row { ButtonRow(T.`import`.startOver, destructive = true, onClick = model::startOver) }
                }
                item { Notes(model.error, importer.loadingNote) }
            }
        }
    }
}

private fun LazyListScope.access(importer: AccountImporterInfo) = group(T.`import`.getAccess) {
    importer.steps.forEachIndexed { index, step ->
        row {
            FormRowLayout {
                Text("${index + 1}", style = Fonts.body.digits, color = palette.muted)
                Text(step, Modifier.weight(1f))
            }
        }
    }
    importer.link?.let { link ->
        row {
            val context = LocalContext.current
            ButtonRow(link.label) { Browser.open(context, link.url) }
        }
    }
}

@Composable
private fun SignIn(model: AccountImportModel) = Column {
    val plain = KeyboardOptions(autoCorrectEnabled = false)
    val hidden = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password)
    Column(Modifier.padding(horizontal = Sizes.margin).padding(top = 24.dp), Arrangement.spacedBy(8.dp)) {
        model.importer.fields.forEachIndexed { index, field ->
            Field(
                model.values[index], { model.values[index] = it }, field.label, keyboard = if (field.isHidden) hidden else plain,
                visual = if (field.isHidden) PasswordVisualTransformation() else VisualTransformation.None,
                fills = when (field.kind) {
                    SignInFieldKind.USERNAME -> ContentType.Username
                    SignInFieldKind.PASSWORD -> ContentType.Password
                    SignInFieldKind.TEXT, SignInFieldKind.SECRET -> null
                },
            )
        }
        Pill(if (model.isSigningIn) T.android.signingIn else T.`import`.loadLibrary, Modifier.fillMaxWidth(), prominent = true, enabled = model.isReady, height = 48.dp, onClick = model::signIn)
    }
    Notes(model.error, model.importer.signInNote)
}

@Composable
private fun Notes(error: CoreException?, note: String) = Column(Modifier.padding(horizontal = 32.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
    if (error != null) Text(error.sentences, style = Fonts.footnote, color = palette.destructive)
    Text(note, style = Fonts.footnote, color = palette.muted)
}

private fun LazyListScope.progress(model: AccountImportModel) = group(footer = model.importer.loadingNote) {
    row {
        val (loaded, total) = model.progress
        Column(Modifier.fillMaxWidth().padding(16.dp), Arrangement.spacedBy(8.dp)) {
            LinearProgressIndicator({ loaded.toFloat() / total.coerceAtLeast(1) }, Modifier.fillMaxWidth(), palette.mark, palette.fill, drawStopIndicator = {})
            Text(if (total == 0) T.`import`.findingSeries else T.`import`.loadedSeries(number = loaded, total = total), style = Fonts.footnote.digits, color = palette.muted)
        }
    }
}
