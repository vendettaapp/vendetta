package party.cleo.vendetta.design

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException

/** A picture on its way out of the app. Its name says what it is, because it goes along. */
class SharedPicture(val data: ByteArray, name: String) {
    val type = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        BitmapFactory.decodeByteArray(data, 0, data.size, this)
    }.outMimeType ?: "image/jpeg"
    val name = "${name.replace('/', '-').trim()}.${MimeTypeMap.getSingleton().getExtensionFromMimeType(type) ?: "jpg"}"
}

class Sharing(private val context: Context) {
    var error by mutableStateOf<CoreException?>(null)
    lateinit var save: ActivityResultLauncher<Intent>
    private var saving: SharedPicture? = null

    /** Other apps only get to see this one file. */
    private suspend fun file(picture: SharedPicture, /** Each way out has its own, so that sharing one doesn't take away what was copied before. */ way: String): Uri = withContext(Dispatchers.IO) {
        val folder = File(context.cacheDir, "shared/$way").apply {
            deleteRecursively()
            mkdirs()
        }
        FileProvider.getUriForFile(context, "${BuildConfig.APPLICATION_ID}.shared", File(folder, picture.name).apply { writeBytes(picture.data) })
    }

    suspend fun share(picture: SharedPicture) {
        val address = file(picture, "sent")
        val send = Intent(Intent.ACTION_SEND).setType(picture.type).putExtra(Intent.EXTRA_STREAM, address).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(null, address)
        context.startActivity(Intent.createChooser(send, null))
    }
    suspend fun copy(picture: SharedPicture) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newUri(context.contentResolver, picture.name, file(picture, "copied")))
    }
    /** Asks where to, and then writes it there. */
    fun save(picture: SharedPicture) {
        saving = picture
        save.launch(Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(picture.type).putExtra(Intent.EXTRA_TITLE, picture.name))
    }
    suspend fun chosen(place: Uri?) {
        val picture = saving
        saving = null
        if (place == null || picture == null) return
        error = failure {
            withContext(Dispatchers.IO) { (context.contentResolver.openOutputStream(place, "wt") ?: throw IOException(T.android.theFileCantBeWritten)).use { it.write(picture.data) } }
        }
    }
}

@Composable
fun rememberSharing(): Sharing {
    val context = LocalContext.current
    val app = app
    val sharing = remember { Sharing(context) }
    sharing.save = rememberLauncherForActivityResult(StartActivityForResult()) { result ->
        app.scope.launch { sharing.chosen(result.data?.data.takeIf { result.resultCode == Activity.RESULT_OK }) }
    }
    ErrorDialog(sharing.error) { sharing.error = null }
    return sharing
}
