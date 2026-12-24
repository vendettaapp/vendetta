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
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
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
 * or an image. Nothing here opens a port, and nothing is remembered between requests except loaded extensions.
 */
object Host {
    /** The sources of each file, by their numbers. */
    private val loaded = ConcurrentHashMap<String, Lazy<Map<Long, Source>>>()

    /** Libraries look for their files with it. Threads that the app brings have none. */
    private val own = Host::class.java.classLoader

    /** The app's own threads have too small a stack for parsing without a JIT. */
    private val threads =
        Executors.newCachedThreadPool { work -> Thread(null, work, "extension", 8L shl 20).apply { isDaemon = true; contextClassLoader = own } }

    /** What [start] still has to do. Most of it fails when it's done twice. */
    private val steps = ArrayDeque(listOf(
        ::startMainLooper,
        { DI.global.addImport(ConfigKodeinModule().create()) },
        {
            // It names an old desktop browser here, but the app gave us the name of its own.
            val agent = System.getProperty("http.agent")
            AndroidCompatInitializer().init()
            if (agent != null) System.setProperty("http.agent", agent)
        },
        WebPages::start,
        { AndroidCompat().startApp(App()) },
    ))

    /** Called before anything else, and again when it failed. [folder] is where extensions keep their settings. */
    @JvmStatic
    @Synchronized
    fun start(folder: String) {
        Thread.currentThread().contextClassLoader = own
        // Found out here, because classes that fail while they are loaded never load again.
        File(folder).let { check((it.isDirectory || it.mkdirs()) && it.canWrite()) { "The folder for sources can't be written" } }
        System.setProperty("suwayomi.tachidesk.config.server.rootDir", folder)
        while (steps.isNotEmpty()) {
            steps.first()()
            steps.removeFirst()
        }
    }

    /**
     * An array of [failed, body]: the first is null, or JSON about what went wrong.
     * [passes] are what sites gave the user for answering their checks.
     */
    @JvmStatic
    fun call(request: ByteArray, passes: ByteArray): Array<ByteArray?> =
        try {
            Passes.current = Json.parseToJsonElement(passes.decodeToString()).jsonArray.map { Pass(it.jsonObject) }
            arrayOf(null, threads.submit<ByteArray> { answer(Json.parseToJsonElement(request.decodeToString()).jsonObject) }.get())
        } catch (e: Throwable) {
            arrayOf(failure((e as? ExecutionException)?.cause ?: e).toString().encodeToByteArray(), null)
        }

    private fun failure(error: Throwable): JsonObject {
        val failure = Failure(error)
        return buildJsonObject {
            put("check", failure.check)
            put("reason", failure.reason)
            put("offline", failure.isOffline)
        }
    }

    private fun answer(request: JsonObject): ByteArray {
        if ("page" in request && "event" in request) return WebPages.heard(request).toString().encodeToByteArray()
        if (request.text("do") == "check") return check().encodeToByteArray()
        val jar = request.text("jar")
        when (request.text("do")) {
            "inspect" -> return Package.inspect(jar, request.text("key")).toString().encodeToByteArray()
            "forget" -> {
                // Not closed, because somebody may still be reading a page of it. It goes once nothing uses it.
                loaded.remove(jar)
                return "null".encodeToByteArray()
            }
        }
        val sources = loaded.computeIfAbsent(jar) { lazy { load(jar, request.text("class")) } }.value
        return runBlocking { Requests.answer(sources, request) }
    }

    /** Only the app for developing has it. */
    private fun check() =
        try {
            Class.forName("vendetta.SelfCheck").getMethod("run").invoke(null) as String
        } catch (_: ClassNotFoundException) {
            "FAILED: this app was built without it"
        }

    private fun load(jar: String, names: String) =
        Requests.sources(URLClassLoader(arrayOf(File(jar).toURI().toURL()), own), names)

    private fun startMainLooper() {
        val ready = CompletableFuture<Unit>()
        Thread({
            Looper.prepareMainLooper()
            ready.complete(Unit)
            while (true) {
                try {
                    Looper.loop()
                } catch (e: Throwable) {
                    // It lets go of exceptions by itself, but not of errors, such as a class that a source misses.
                    Log.e("Vendetta", "A source failed on the main thread", e)
                }
            }
        }, "Android main looper").apply { isDaemon = true }.start()
        ready.join()
    }

    /** For trying it on a computer: each line is a request, and each answer starts with what it is. */
    @JvmStatic
    fun main(arguments: Array<String>) {
        start(arguments[0])
        for (line in generateSequence(::readLine)) {
            val (failure, body) = call(line.encodeToByteArray(), "[]".encodeToByteArray())
            println(if (failure != null) "FAILED ${failure.decodeToString()}" else "BODY ${Base64.getEncoder().encodeToString(body)}")
        }
    }
}

// A source's preferences, for `Requests`.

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
