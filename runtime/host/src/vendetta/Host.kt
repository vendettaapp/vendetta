package vendetta

import android.app.Application
import androidx.preference.Preference
import androidx.preference.PreferenceScreen
import android.os.Looper
import android.util.Log
import eu.kanade.tachiyomi.App
import eu.kanade.tachiyomi.source.ConfigurableSource
import eu.kanade.tachiyomi.source.Source
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.kodein.di.DI
import org.kodein.di.conf.global
import uy.kohesive.injekt.Injekt
import uy.kohesive.injekt.api.get
import xyz.nulldev.androidcompat.AndroidCompat
import xyz.nulldev.androidcompat.AndroidCompatInitializer
import xyz.nulldev.ts.config.ConfigKodeinModule
import java.io.File
import java.net.URLClassLoader
import java.util.Base64
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors

/**
 * Runs Mihon extensions for Vendetta. The app calls [call] over JNI with a request in JSON and gets JSON back,
 * or an image. The host opens no port and keeps no state between requests except the loaded extensions.
 */
object Host {
    /** The sources in each extension file, by source ID. */
    private val sourcesByFile = ConcurrentHashMap<String, Lazy<Map<Long, Source>>>()

    /** Set as the context class loader of threads, which libraries load their resources with. Threads attached over JNI have none. */
    private val hostClassLoader = Host::class.java.classLoader

    /** Runs requests with a stack of 8 MB. The app's threads have too small a stack for parsers, which need more of it without a JIT. */
    private val executor =
        Executors.newCachedThreadPool { work -> Thread(null, work, "extension", 8L shl 20).apply { isDaemon = true; contextClassLoader = hostClassLoader } }

    /** The steps that [start] hasn't completed yet. Most of them fail when they run twice. */
    private val startupSteps = ArrayDeque(listOf(
        ::startMainLooper,
        { DI.global.addImport(ConfigKodeinModule().create()) },
        {
            // The initializer sets the user agent of an old desktop browser. The app has set the one of its web view, which must stay.
            val userAgent = System.getProperty("http.agent")
            AndroidCompatInitializer().init()
            if (userAgent != null) System.setProperty("http.agent", userAgent)
        },
        WebPages::register,
        { AndroidCompat().startApp(App()) },
    ))

    /** Must be called first. After a failure it can be called again and continues at the failed step. Extensions store their settings in [folder]. */
    @JvmStatic
    @Synchronized
    fun start(folder: String) {
        Thread.currentThread().contextClassLoader = hostClassLoader
        // Checked up front, because a class whose static initializer fails can't be loaded again.
        File(folder).let { check((it.isDirectory || it.mkdirs()) && it.canWrite()) { "The folder for sources can't be written" } }
        System.setProperty("suwayomi.tachidesk.config.server.rootDir", folder)
        while (startupSteps.isNotEmpty()) {
            startupSteps.first()()
            startupSteps.removeFirst()
        }
    }

    /**
     * Runs a request and returns [failure, body], of which one is null. The failure is JSON, see [Failure].
     * [clearances] is a JSON array with the cookies from completed site checks.
     */
    @JvmStatic
    fun call(request: ByteArray, clearances: ByteArray): Array<ByteArray?> =
        try {
            Clearances.current = Json.parseToJsonElement(clearances.decodeToString()).jsonArray.map { Clearance(it.jsonObject) }
            arrayOf(null, executor.submit<ByteArray> { answer(Json.parseToJsonElement(request.decodeToString()).jsonObject) }.get())
        } catch (e: Throwable) {
            arrayOf(Failure((e as? ExecutionException)?.cause ?: e).json.toString().encodeToByteArray(), null)
        }

    private fun answer(request: JsonObject): ByteArray {
        if ("page" in request && "event" in request) return WebPages.handleEvent(request).toString().encodeToByteArray()
        if (request.text("do") == "check") return runSelfCheck().encodeToByteArray()
        if (request.text("do") == "cookies") {
            PageCookies.save(request.getValue("cookies").jsonArray)
            return "null".encodeToByteArray()
        }
        val jar = request.text("jar")
        when (request.text("do")) {
            "inspect" -> return ExtensionPackage.inspect(jar, request.text("key")).toString().encodeToByteArray()
            "forget" -> {
                // The class loader isn't closed, because another thread may still be loading a page with it. It is garbage collected later.
                sourcesByFile.remove(jar)
                return "null".encodeToByteArray()
            }
        }
        val sources = sourcesByFile.computeIfAbsent(jar) { lazy { loadSources(jar, request.text("class")) } }.value
        return runBlocking { Requests.answer(sources, request) }
    }

    /** Runs `SelfCheck`, which only debug builds contain. */
    private fun runSelfCheck() =
        try {
            Class.forName("vendetta.SelfCheck").getMethod("run").invoke(null) as String
        } catch (_: ClassNotFoundException) {
            "FAILED: this app was built without it"
        }

    private fun loadSources(jar: String, classNames: String) =
        Requests.sources(URLClassLoader(arrayOf(File(jar).toURI().toURL()), hostClassLoader), classNames)

    private fun startMainLooper() {
        val ready = CompletableFuture<Unit>()
        Thread({
            Looper.prepareMainLooper()
            ready.complete(Unit)
            while (true) {
                try {
                    Looper.loop()
                } catch (e: Throwable) {
                    // The looper itself handles exceptions but not errors, such as a missing class.
                    Log.e("Vendetta", "A source failed on the main thread", e)
                }
            }
        }, "Android main looper").apply { isDaemon = true }.start()
        ready.join()
    }

    /** Runs the host on a computer. Each input line is a request, and each output line starts with FAILED or BODY. */
    @JvmStatic
    fun main(arguments: Array<String>) {
        start(arguments[0])
        for (line in generateSequence(::readLine)) {
            val (failure, body) = call(line.encodeToByteArray(), "[]".encodeToByteArray())
            println(if (failure != null) "FAILED ${failure.decodeToString()}" else "BODY ${Base64.getEncoder().encodeToString(body)}")
        }
    }
}

// Access to a source's preferences for `SourceSettings`. Android has its own implementation.

internal fun preferences(source: Source): List<Preference> {
    val app = Injekt.get<Application>()
    val screen = PreferenceScreen(app)
    screen.sharedPreferences = app.getSharedPreferences("source_${source.id}", 0)
    (source as ConfigurableSource).setupPreferenceScreen(screen)
    return screen.preferences
}
internal val Preference.isShown get() = visible
internal val Preference.current: Any? get() = currentValue
internal fun Preference.save(value: Any) = saveNewValue(value)
