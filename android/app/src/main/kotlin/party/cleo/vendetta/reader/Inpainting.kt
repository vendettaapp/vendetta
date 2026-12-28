package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Process
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.Inpainter
import party.cleo.vendetta.core.isInpaintingModel
import party.cleo.vendetta.core.inpaintingModel
import party.cleo.vendetta.core.inpaintingWindow
import party.cleo.vendetta.core.unpackInpaintingModel
import party.cleo.vendetta.design.download

/** Fills hidden parts in drawings with a neural network. The model is an optional download, and inpainting is on as long as its file exists. */
// parity: reader.repaint
object Inpainting {
    sealed interface State {
        data object Off : State
        /** The progress of the download, from 0 to 1. */
        data class Loading(val progress: Float) : State
        data object Ready : State
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    /** Not part of backups, as the model can be downloaded again. */
    private val folder get() = File(VendettaApp.context.noBackupFilesDir, "painter")
    private val file get() = File(folder, "painter.bin")
    var state by mutableStateOf(if (file.exists()) State.Ready else State.Off)
        private set
    val isReady by derivedStateOf { state == State.Ready }
    private var switchTask: Job? = null

    fun setEnabled(isOn: Boolean) {
        val previous = switchTask
        previous?.cancel()
        state = if (isOn) State.Loading(0f) else State.Off
        switchTask = scope.launch {
            // Waits for the previous task. Otherwise it could delete the new model, or restore a deleted one.
            previous?.join()
            remove()
            if (!isOn) return@launch
            val error = failure { load() }
            state = if (error == null) State.Ready else State.Off
            error?.tell()
        }
    }

    private suspend fun load() = withContext(Dispatchers.IO) {
        val temporaryFolder = File(VendettaApp.context.cacheDir, "painter-new")
        try {
            temporaryFolder.deleteRecursively()
            temporaryFolder.mkdirs()
            val archive = File(temporaryFolder, "painter.zip")
            download(inpaintingModel().url, archive) { progress -> launch(Dispatchers.Main) { state = State.Loading(progress) } }
            if (!isInpaintingModel(archive.path)) throw IOException("The painter's file isn't as it was made")
            unpackInpaintingModel(archive.path, temporaryFolder.path)
            ensureActive()
            folder.mkdirs()
            // Moved at the end, as the model counts as ready once the file exists.
            if (!File(temporaryFolder, file.name).renameTo(file)) throw IOException("The painter's file can't be kept")
        } finally { temporaryFolder.deleteRecursively() }
    }
    /** On the worker, so that it never runs during inpainting. */
    private suspend fun remove() = withContext(worker) {
        closeModel()
        folder.deleteRecursively()
    }

    // One input at a time, and with a low priority, as it uses the whole CPU.
    private val worker = Executors.newSingleThreadExecutor { work ->
        Thread({
            Process.setThreadPriority(5)
            work.run()
        }, "painter").apply { isDaemon = true }
    }.asCoroutineDispatcher()
    private var inpainter: Inpainter? = null
    private var unloadTask: Job? = null

    /** Unloads the model, as it takes a lot of memory. */
    fun unload() { scope.launch(worker) { closeModel() } }
    private fun closeModel() {
        inpainter?.close()
        inpainter = null
    }

    /** The part of an image that the network needs. The rest can leave the memory while it runs. */
    class InpaintingInput(source: Bitmap, val area: Rect) {
        private val window = inpaintingWindow(PixelRect(area.left.toUInt(), area.top.toUInt(), area.width().toUInt(), area.height().toUInt()), source.width.toUInt(), source.height.toUInt(), false)
        /** The position of [area] in the input. */
        val areaInWindow = Rect(area).apply { offset(-window.x.toInt(), -window.y.toInt()) }
        val image = source.copyOnWhite(Rect(window.x.toInt(), window.y.toInt(), (window.x + window.width).toInt(), (window.y + window.height).toInt()))
    }

    /** Fills the area of the input. */
    suspend fun inpaint(input: InpaintingInput) {
        unloadTask?.cancel()
        try {
            withContext(worker) {
                val inpainter = inpainter ?: Inpainter(file.path).also { inpainter = it }
                input.image.editPixels { inpainter.inpaint(it, input.image.width.toUInt(), input.areaInWindow.run { PixelRect(left.toUInt(), top.toUInt(), width().toUInt(), height().toUInt()) }) }
            }
        } finally {
            unloadTask = scope.launch {
                delay(40_000)
                unload()
            }
        }
    }
}
