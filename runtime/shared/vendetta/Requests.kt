package vendetta

import eu.kanade.tachiyomi.network.GET
import eu.kanade.tachiyomi.source.CatalogueSource
import eu.kanade.tachiyomi.source.ConfigurableSource
import eu.kanade.tachiyomi.source.Source
import eu.kanade.tachiyomi.source.SourceFactory
import eu.kanade.tachiyomi.source.model.MangasPage
import eu.kanade.tachiyomi.source.model.Page
import eu.kanade.tachiyomi.source.model.SChapter
import eu.kanade.tachiyomi.source.model.SManga
import eu.kanade.tachiyomi.source.online.HttpSource
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import okhttp3.Call

/**
 * What the app asks extensions for, in JSON. iPhone and Android share this folder. How an extension is loaded, and how its
 * preferences are kept, is up to each.
 */
internal object Requests {
    suspend fun answer(sources: Map<Long, Source>, request: JsonObject): ByteArray {
        fun source() = sources[request.text("source").toLong()] ?: error("This source is no longer there.")
        fun catalogue() = source() as? CatalogueSource ?: error("This source has no lists.")
        fun web() = source() as? HttpSource ?: error("This source has no website.")

        return when (val what = request.text("do")) {
            "sources" -> buildJsonArray { sources.values.forEach { add(describe(it)) } }
            "popular" -> results(catalogue().getPopularManga(request.page()))
            "latest" -> results(catalogue().getLatestUpdates(request.page()))
            "search" -> search(catalogue(), request.text("query"), request["filters"]?.jsonArray.orEmpty(), request.page())
            "filters" -> filters(catalogue().getFilterList())
            "details" -> details(source(), manga(request["manga"]!!.jsonObject))
            "chapters" -> chapters(source(), manga(request["manga"]!!.jsonObject))
            "pages" -> pages(source(), chapter(request["chapter"]!!.jsonObject))
            "site" -> site(web(), chapter(request["chapter"]!!.jsonObject), manga(request["manga"]!!.jsonObject))
            "settings" -> settings(source())
            "change" -> change(source(), request["position"]!!.jsonPrimitive.int, request["value"]!!)
            "page" -> return roomy { page(web(), request["page"]!!.jsonObject) }
            "cover" -> return web().run { client.newCall(GET(request.text("url"), headers)).image() }
            else -> error("Unknown request $what")
        }.toString().encodeToByteArray()
    }

    /** Makes what the classes in [names] bring. */
    fun sources(loader: ClassLoader, names: String): Map<Long, Source> =
        names.split(';').map { it.trim() }.filter { it.isNotEmpty() }
            .flatMap { name ->
                when (val made = loader.loadClass(name).getDeclaredConstructor().newInstance()) {
                    is SourceFactory -> made.createSources()
                    is Source -> listOf(made)
                    else -> error("This isn't a manga source.")
                }
            }.associateBy { it.id }

    private fun describe(source: Source) =
        buildJsonObject {
            // As text, because JSON readers round numbers this large.
            put("id", source.id.toString())
            put("name", source.name)
            put("language", source.lang)
            put("settings", source is ConfigurableSource)
            put("latest", source is CatalogueSource && source.supportsLatest)
        }

    // Reading

    private fun results(found: MangasPage) =
        buildJsonObject {
            put("more", found.hasNextPage)
            put("items", buildJsonArray { found.mangas.forEach { add(describe(it)) } })
        }

    private suspend fun search(source: CatalogueSource, query: String, changes: List<JsonElement>, page: Int): JsonElement {
        val filters = source.getFilterList()
        choose(filters, changes)
        return results(source.getSearchManga(page, query, filters))
    }

    private suspend fun details(source: Source, manga: SManga): JsonElement {
        val found = source.getMangaUpdate(manga, emptyList(), fetchDetails = true, fetchChapters = false).manga()
        // Extensions leave out what the lists said already.
        fun missing(read: () -> String?) = try { read().isNullOrEmpty() } catch (_: UninitializedPropertyAccessException) { true }
        if (missing { found.url }) found.url = manga.url
        if (missing { found.title }) found.title = manga.title
        if (missing { found.thumbnail_url }) found.thumbnail_url = manga.thumbnail_url
        return buildJsonObject {
            put("manga", describe(found))
            put("author", found.author)
            put("artist", found.artist)
            put("description", found.description)
            val genres = try { found.genres } catch (_: AbstractMethodError) { emptyList() }
            put("genres", buildJsonArray { genres.ifEmpty { found.genre?.split(",").orEmpty() }.forEach { add(it.trim()) } })
            put("status", found.status)
            put("site", (source as? HttpSource)?.let { web -> runCatching { web.getMangaUrl(found) }.getOrNull() })
        }
    }

    private suspend fun chapters(source: Source, manga: SManga): JsonElement {
        val chapters = source.getMangaUpdate(manga, emptyList(), fetchDetails = false, fetchChapters = true).chapters()
        return buildJsonArray {
            for (chapter in chapters) {
                if (source is HttpSource) source.prepareNewChapter(chapter, manga)
                chapter.name = tidy(chapter.name, manga.title)
                add(describe(chapter, ChapterNumber.find(manga.title, chapter.name, chapter.chapter_number.toDouble())))
            }
        }
    }

    /** As Mihon does before it keeps a chapter. Some extensions read the name again later and count on it. */
    private fun tidy(name: String, title: String) =
        name.trim().removePrefix(title).trim { it.isWhitespace() || it in "-_,:" }.ifEmpty { name.trim() }

    private suspend fun pages(source: Source, chapter: SChapter): JsonElement =
        buildJsonArray {
            for (page in source.getPageList(chapter)) {
                add(buildJsonObject {
                    put("index", page.index)
                    put("url", page.url)
                    put("image", page.imageUrl)
                })
            }
        }

    /** Where the chapter is on the website, or at least its series. Extensions that can't tell fail. */
    private fun site(source: HttpSource, chapter: SChapter, manga: SManga): JsonElement {
        fun address(read: () -> String) = runCatching(read).getOrNull()?.takeIf { it.startsWith("http") }
        return JsonPrimitive(address { source.getChapterUrl(chapter) } ?: address { source.getMangaUrl(manga) })
    }

    /** Pages that an extension puts together take a lot of memory. When several don't fit, they go one by one. */
    private suspend fun <T> roomy(work: suspend () -> T): T =
        try {
            work()
        } catch (e: Throwable) {
            if (generateSequence(e) { it.cause }.take(20).none { it is OutOfMemoryError }) throw e
            alone.withLock {
                System.gc()
                work()
            }
        }
    private val alone = Mutex()

    private suspend fun page(source: HttpSource, page: JsonObject): ByteArray {
        val wanted = Page(page["index"]!!.jsonPrimitive.int, page.text("url"), page["image"]?.jsonPrimitive?.contentOrNull)
        if (wanted.imageUrl.isNullOrEmpty()) wanted.imageUrl = source.getImageUrl(wanted)
        return source.client.newCall(source.imageRequest(wanted)).image()
    }

    /** On this thread, because OkHttp's own ones only take five requests to a site at a time. Ends when nobody waits anymore. */
    private suspend fun Call.image(): ByteArray =
        suspendCancellableCoroutine { waiting ->
            waiting.invokeOnCancellation { cancel() }
            waiting.resumeWith(runCatching {
                execute().use {
                    if (!it.isSuccessful) error("The site answered with status ${it.code}.")
                    it.body.bytes()
                }
            })
        }
}

private fun JsonObject.page() = getValue("page").jsonPrimitive.int
internal fun JsonObject.text(name: String) = getValue(name).jsonPrimitive.content
