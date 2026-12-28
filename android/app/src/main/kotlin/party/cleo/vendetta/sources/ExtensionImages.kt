package party.cleo.vendetta.sources

import coil3.ImageLoader
import coil3.Uri
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.disk.DiskCache
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.request.Options
import java.io.IOException
import okio.Buffer
import party.cleo.vendetta.app.VendettaApp

/** Covers and pages of extensions. Those add headers and undo scrambling, so no plain address leads to them. */
class ExtensionImages(private val address: String, private val options: Options, private val disk: DiskCache?) : Fetcher {
    /** Kept like any other cover: the library shows them at every start, and without a connection. */
    override suspend fun fetch(): SourceFetchResult {
        // The user's own files are here anyway.
        if (address.startsWith("$SCHEME://files/")) return SourceFetchResult(ImageSource(Buffer().write(load(address)), options.fileSystem), null, DataSource.DISK)
        disk?.openSnapshot(address)?.let { return SourceFetchResult(ImageSource(it.data, disk.fileSystem, address, it), null, DataSource.DISK) }
        val data = load(address)
        disk?.openEditor(address)?.let { editor ->
            try {
                disk.fileSystem.write(editor.data) { write(data) }
                editor.commit()
            } catch (_: IOException) { editor.abort() }
        }
        return SourceFetchResult(ImageSource(Buffer().write(data), options.fileSystem), null, DataSource.NETWORK)
    }

    object Factory : Fetcher.Factory<Uri> {
        override fun create(data: Uri, options: Options, imageLoader: ImageLoader) = if (data.scheme == SCHEME) ExtensionImages(data.toString(), options, imageLoader.diskCache) else null
    }

    companion object {
        const val SCHEME = "extension"
        suspend fun load(address: String, isAwaited: Boolean = false): ByteArray = VendettaApp.context.start().getOrThrow().runInBackground { fetchExtensionImage(address, isAwaited) }
    }
}
