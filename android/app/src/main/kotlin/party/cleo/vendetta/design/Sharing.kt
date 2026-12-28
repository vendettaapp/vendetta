package party.cleo.vendetta.design

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.annotation.RequiresApi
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

/** A picture on its way out of the app. Its name says what it is, because it goes along. In the gallery, [series] has a folder. */
class SharedImage(val data: ByteArray, name: String, val series: String) {
    val type = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        BitmapFactory.decodeByteArray(data, 0, data.size, this)
    }.outMimeType ?: "image/jpeg"
    val name = "${name.replace('/', '-').trim()}.${MimeTypeMap.getSingleton().getExtensionFromMimeType(type) ?: "jpg"}"
}

class Sharing(private val context: Context) {
    var error by mutableStateOf<CoreException?>(null)
    lateinit var save: ActivityResultLauncher<Intent>
    /** What to do with the place that is being asked for. */
    private var saving: (suspend (Uri) -> Unit)? = null

    /** Other apps only get to see these files. */
    private suspend fun shareFolder(/** Each way out has its own, so that sharing one doesn't take away what was copied before. */ purpose: String) = withContext(Dispatchers.IO) {
        File(context.cacheDir, "shared/$purpose").apply {
            deleteRecursively()
            mkdirs()
        }
    }
    private suspend fun File.add(picture: SharedImage): Uri = withContext(Dispatchers.IO) {
        FileProvider.getUriForFile(context, "${BuildConfig.APPLICATION_ID}.shared", File(this@add, picture.name).apply { writeBytes(picture.data) })
    }

    suspend fun share(picture: SharedImage) = share(listOf(picture)) { it }
    /** Each is written before the next one is made, because all of them may be more than fits in memory. */
    suspend fun <T> share(all: List<T>, picture: suspend (T) -> SharedImage?) {
        val folder = shareFolder("sent")
        var type = "image/*"
        val addresses = all.mapNotNull { one ->
            picture(one)?.let {
                type = it.type
                folder.add(it)
            }
        }.ifEmpty { return }
        val send = if (addresses.size == 1) Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, addresses[0])
            else Intent(Intent.ACTION_SEND_MULTIPLE).setType("image/*").putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(addresses))
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(null, addresses[0]).apply { addresses.drop(1).forEach { addItem(ClipData.Item(it)) } }
        context.startActivity(Intent.createChooser(send, null))
    }
    suspend fun copy(picture: SharedImage) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newUri(context.contentResolver, picture.name, shareFolder("copied").add(picture)))
    }
    suspend fun save(picture: SharedImage) {
        if (Build.VERSION.SDK_INT >= 29) return save(listOf(picture)) { it }
        // Older ones don't let an app into the gallery just like that, so they ask where to.
        saving = { writeTo(picture, it) }
        save.launch(Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(picture.type).putExtra(Intent.EXTRA_TITLE, picture.name))
    }
    // parity: reader.save
    /** One after the other. */
    suspend fun <T> save(all: List<T>, picture: suspend (T) -> SharedImage?) {
        if (Build.VERSION.SDK_INT >= 29) {
            for (one in all) picture(one)?.let { addToGallery(it) }
            return Toast.makeText(context, T.android.savedToPictures, Toast.LENGTH_SHORT).show()
        }
        saving = { place ->
            val folder = DocumentsContract.buildDocumentUriUsingTree(place, DocumentsContract.getTreeDocumentId(place))
            for (one in all) {
                val made = picture(one) ?: continue
                val file = withContext(Dispatchers.IO) { DocumentsContract.createDocument(context.contentResolver, folder, made.type, made.name) }
                writeTo(made, file ?: throw IOException(T.android.theFileCantBeWritten))
            }
        }
        save.launch(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE))
    }
    @RequiresApi(29)
    private suspend fun addToGallery(picture: SharedImage) = withContext(Dispatchers.IO) {
        val about = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, picture.name)
            put(MediaStore.MediaColumns.MIME_TYPE, picture.type)
            put(MediaStore.MediaColumns.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/Vendetta/${picture.series.replace('/', '-').trim()}")
            // It stays hidden until all of it is there.
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val files = context.contentResolver
        val place = files.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, about) ?: throw IOException(T.android.theFileCantBeWritten)
        try {
            writeTo(picture, place)
            files.update(place, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (e: Exception) {
            files.delete(place, null, null)
            throw e
        }
    }
    private suspend fun writeTo(picture: SharedImage, place: Uri) = withContext(Dispatchers.IO) {
        (context.contentResolver.openOutputStream(place, "wt") ?: throw IOException(T.android.theFileCantBeWritten)).use { it.write(picture.data) }
    }
    suspend fun writeToPicked(place: Uri?) {
        val write = saving ?: return
        saving = null
        if (place != null) error = failure { write(place) }
    }
}

@Composable
fun rememberSharing(): Sharing {
    val context = LocalContext.current
    val app = app
    val sharing = remember { Sharing(context) }
    sharing.save = rememberLauncherForActivityResult(StartActivityForResult()) { result ->
        app.scope.launch { sharing.writeToPicked(result.data?.data.takeIf { result.resultCode == Activity.RESULT_OK }) }
    }
    ErrorDialog(sharing.error) { sharing.error = null }
    return sharing
}
