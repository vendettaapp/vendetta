package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SignIn
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** Runs a sign-in, which happens in the browser or in a sheet. */
class SignInModel(private val tracker: Tracker, private val app: AppModel) {
    var isBusy by mutableStateOf(false)
        private set
    var error by mutableStateOf<CoreException?>(null)

    var showsForm by mutableStateOf(false)

    fun start() = if (tracker.signIn == SignIn.Browser) signIn { signIn(tracker) } else showsForm = true
    fun submit(name: String, secret: String) = signIn { signIn(tracker, name, secret) }

    private fun signIn(work: suspend AppModel.() -> Unit) {
        isBusy = true
        app.scope.launch {
            error = failure { app.work() }
            if (error == null) showsForm = false
            isBusy = false
        }
    }
}

@Composable
fun rememberSignIn(tracker: Tracker): SignInModel {
    val app = app
    val model = remember(tracker.id) { SignInModel(tracker, app) }
    if (model.showsForm) SignInSheet(tracker, model)
    ErrorDialog(model.error) { model.error = null }
    return model
}

/** For trackers without a sign-in page of their own. What is typed is gone with the sheet. */
// parity: trackers.sign-in-here
@Composable
private fun SignInSheet(tracker: Tracker, model: SignInModel) = Sheet({ model.showsForm = false }, preventsDismissal = model.isBusy) { close ->
    val context = LocalContext.current
    val way = tracker.signIn
    val isToken = way is SignIn.Token
    val page = (way as? SignIn.Token)?.pageUrl ?: (way as? SignIn.Password)?.pageUrl
    var name by remember { mutableStateOf("") }
    var secret by remember { mutableStateOf("") }
    val isReady = secret.isNotEmpty() && (isToken || name.isNotEmpty()) && !model.isBusy
    val send = { if (isReady) model.submit(name, secret) }
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { first.requestFocus() }
    SheetBar(T.signIn.title(tracker.name), leading = { BarTextButton(T.common.cancel, !model.isBusy, close) }, trailing = {
        if (model.isBusy) CircularProgressIndicator(Modifier.padding(end = 16.dp).size(20.dp), strokeWidth = 2.dp) else BarTextButton(T.library.signIn, isReady, send)
    })
    Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = 24.dp), Arrangement.spacedBy(8.dp)) {
        if (!isToken) Field(
            name, { name = it }, T.library.usernameOrEmail, Modifier.focusRequester(first), fills = ContentType.Username,
            keyboard = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Next),
        )
        Field(
            secret, { secret = it }, if (isToken) T.library.token else T.library.password, if (isToken) Modifier.focusRequester(first) else Modifier, fills = if (isToken) null else ContentType.Password,
            keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = ImeAction.Go), visual = PasswordVisualTransformation(), onSubmit = send,
        )
        Text(
            if (isToken) T.signIn.tokenExplained(tracker.name) else T.signIn.passwordExplained(tracker.name),
            Modifier.padding(horizontal = 16.dp), style = Fonts.footnote, color = palette.muted,
        )
        if (page != null) Text(
            if (isToken) T.library.getAToken else T.library.createAnAccount, Modifier.padding(horizontal = 16.dp).pressable { Browser.open(context, page) }.padding(vertical = 8.dp),
            style = Fonts.subheadline.semibold, color = palette.link,
        )
    }
}

@Composable
fun SignInButton(tracker: Tracker, title: String, modifier: Modifier = Modifier, prominent: Boolean = true, height: Dp = 48.dp) {
    val model = rememberSignIn(tracker)
    Pill(if (model.isBusy) T.android.signingIn else title, modifier, prominent = prominent, enabled = !model.isBusy, height = height, onClick = model::start)
}
