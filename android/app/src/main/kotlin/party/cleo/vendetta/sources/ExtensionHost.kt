package party.cleo.vendetta.sources

import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.os.Build
import dalvik.system.PathClassLoader
import eu.kanade.tachiyomi.AppModule
import eu.kanade.tachiyomi.source.Source
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.coroutineContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.host
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ExtensionRuntime
import party.cleo.vendetta.core.parseSourceError
import uy.kohesive.injekt.Injekt
import vendetta.Failure
import vendetta.Requests
import vendetta.text

/** Runs Mihon extensions. They are Android packages, which a class loader opens inside the app without installing them. Those that need a web page use Android's own web view. */
// parity: sources.web-view
object ExtensionHost : ExtensionRuntime {
    private val loaded = ConcurrentHashMap<String, Lazy<Map<Long, Source>>>()
    /** What extensions ask for by its class. */
    private val started by lazy { Injekt.importModule(AppModule(VendettaApp.context)) }

    override suspend fun call(request: String, isAwaited: Boolean): ByteArray = withContext(Dispatchers.IO) {
        val sent = System.currentTimeMillis()
        try { run(request) } catch (check: CoreException.Challenge) {
            // Extensions send their requests in their own ways, so only the whole call is known to be one that the user waits for.
            val url = check.url.toHttpUrlOrNull()
            if (url == null || !SiteCheck.solve(url, sent, isAwaited)) throw check
            try { run(request) } catch (again: CoreException.Challenge) {
                SiteCheck.decline(again.url.host())
                throw again
            }
        }
    }

    private suspend fun run(request: String): ByteArray = try {
        handleRequest(Json.parseToJsonElement(request).jsonObject)
    } catch (e: Throwable) {
        coroutineContext.ensureActive()
        // Extensions are foreign code, so anything can go wrong.
        throw parseSourceError(Failure(e).json.toString(), Connection.isOffline)
    }

    private suspend fun handleRequest(request: JsonObject): ByteArray {
        val file = request.text("jar")
        val what = request.text("do")
        when (what) {
            "inspect" -> return inspect(file, request.text("key")).toString().encodeToByteArray()
            "forget" -> {
                loaded.remove(file)
                return "null".encodeToByteArray()
            }
        }
        started
        val sources = loaded.computeIfAbsent(file) {
            lazy { Requests.sources(PathClassLoader(file, null, javaClass.classLoader), request.text("class")) }
        }.value
        // Preferences may show messages when they change, which only works there.
        val place = if (what in listOf("settings", "change")) Dispatchers.Main else Dispatchers.IO
        return withContext(place) { Requests.answer(sources, request) }
    }

    /** What an extension's manifest says, after checking that it was signed with [key], the certificate's SHA-256. */
    private fun inspect(path: String, key: String): JsonObject {
        // Android refuses to run a file that something could still change.
        File(path).setReadOnly()
        @Suppress("DEPRECATION") // Android 9 only reads the new kind of signatures together with the old.
        val flags = PackageManager.GET_META_DATA or PackageManager.GET_SIGNATURES or (if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES else 0)
        val found = VendettaApp.context.packageManager.getPackageArchiveInfo(path, flags) ?: error(T.android.thisIsntASource)
        if (found.signers.none { it.equals(key, ignoreCase = true) }) error(T.android.notSignedByItsRepository)
        val classes = found.applicationInfo?.metaData?.getString("tachiyomi.extension.class") ?: error(T.android.thisIsntAMangaSource)
        return buildJsonObject {
            put("package", found.packageName)
            put("class", classes.split(';').joinToString(";") { it.trim().let { name -> if (name.startsWith('.')) found.packageName + name else name } })
        }
    }

    private val PackageInfo.signers: List<String>
        get() {
            @Suppress("DEPRECATION")
            val certificates = if (Build.VERSION.SDK_INT >= 28) signingInfo?.apkContentsSigners else signatures
            return certificates.orEmpty().map { MessageDigest.getInstance("SHA-256").digest(it.toByteArray()).joinToString("") { byte -> "%02x".format(byte) } }
        }
}
