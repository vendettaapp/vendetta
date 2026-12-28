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
 * Answers the app's requests to extensions, in JSON. iPhone and Android share this code. Each platform loads the extensions and stores
 * their preferences in its own way.
 */
internal object Requests {
    suspend fun answer(sources: Map<Long, Source>, request: JsonObject): ByteArray {
        fun source() = sources[request.text("source").toLong()] ?: error("This source is no longer there.")
        fun catalogue() = source() as? CatalogueSource ?: error("This source has no lists.")
        fun web() = source() as? HttpSource ?: error("This source has no website.")

        return when (val action = request.text("do")) {
            "sources" -> buildJsonArray { sources.values.forEach { add(toJson(it)) } }
            "popular" -> pageToJson(catalogue().getPopularManga(request.page()))
            "latest" -> pageToJson(catalogue().getLatestUpdates(request.page()))
            "search" -> search(catalogue(), request.text("query"), request["filters"]?.jsonArray.orEmpty(), request.page())
            "filters" -> filtersToJson(catalogue().getFilterList())
            "details" -> details(source(), parseManga(request["manga"]!!.jsonObject))
            "chapters" -> chapters(source(), parseManga(request["manga"]!!.jsonObject))
            "pages" -> pages(source(), parseChapter(request["chapter"]!!.jsonObject))
            "site" -> websiteUrl(web(), parseChapter(request["chapter"]!!.jsonObject), parseManga(request["manga"]!!.jsonObject))
            "home" -> JsonPrimitive((source() as? HttpSource)?.baseUrl)
            "settings" -> settingsToJson(source())
            "change" -> changeSetting(source(), request["position"]!!.jsonPrimitive.int, request["value"]!!)
            "page" -> return withMemoryRetry { page(web(), request["page"]!!.jsonObject) }
            "cover" -> return web().run { client.newCall(GET(request.text("url"), headers)).fetchImage() }
            else -> error("Unknown request $action")
        }.toString().encodeToByteArray()
    }

    /** Creates the sources of an extension by their IDs. [classNames] has the names of its source classes or factories, separated by semicolons. */
    fun sources(loader: ClassLoader, classNames: String): Map<Long, Source> =
        classNames.split(';').map { it.trim() }.filter { it.isNotEmpty() }
            .flatMap { name ->
                when (val instance = loader.loadClass(name).getDeclaredConstructor().newInstance()) {
                    is SourceFactory -> instance.createSources()
                    is Source -> listOf(instance)
                    else -> error("This isn't a manga source.")
                }
            }.associateBy { it.id }

    private fun toJson(source: Source) =
        buildJsonObject {
            // A string, because JSON parsers round numbers this large.
            put("id", source.id.toString())
            put("name", source.name)
            put("language", source.lang)
            put("settings", source is ConfigurableSource)
            put("latest", source is CatalogueSource && source.supportsLatest)
        }

    private fun pageToJson(page: MangasPage) =
        buildJsonObject {
            put("more", page.hasNextPage)
            put("items", buildJsonArray { page.mangas.forEach { add(toJson(it)) } })
        }

    private suspend fun search(source: CatalogueSource, query: String, changes: List<JsonElement>, page: Int): JsonElement {
        val filters = source.getFilterList()
        applyChanges(filters, changes)
        return pageToJson(source.getSearchManga(page, query, filters))
    }

    private suspend fun details(source: Source, manga: SManga): JsonElement {
        val result = source.getMangaUpdate(manga, emptyList(), fetchDetails = true, fetchChapters = false).manga()
        // Extensions may leave out fields that the lists already contained.
        fun isMissing(read: () -> String?) = try { read().isNullOrEmpty() } catch (_: UninitializedPropertyAccessException) { true }
        if (isMissing { result.url }) result.url = manga.url
        if (isMissing { result.title }) result.title = manga.title
        if (isMissing { result.thumbnail_url }) result.thumbnail_url = manga.thumbnail_url
        return buildJsonObject {
            put("manga", toJson(result))
            put("author", result.author)
            put("artist", result.artist)
            put("description", result.description)
            val genres = try { result.genres } catch (_: AbstractMethodError) { emptyList() }
            put("genres", buildJsonArray { genres.ifEmpty { result.genre?.split(",").orEmpty() }.forEach { add(it.trim()) } })
            put("status", result.status)
            put("site", (source as? HttpSource)?.let { web -> runCatching { web.getMangaUrl(result) }.getOrNull() })
        }
    }

    private suspend fun chapters(source: Source, manga: SManga): JsonElement {
        val chapters = source.getMangaUpdate(manga, emptyList(), fetchDetails = false, fetchChapters = true).chapters()
        return buildJsonArray {
            for (chapter in chapters) {
                if (source is HttpSource) source.prepareNewChapter(chapter, manga)
                chapter.name = removeTitle(chapter.name, manga.title)
                add(toJson(chapter, ChapterNumber.find(manga.title, chapter.name, chapter.chapter_number.toDouble())))
            }
        }
    }

    /** Removes the series title from a chapter name, as Mihon does before it saves a chapter. Some extensions rely on that when they get the name back. */
    private fun removeTitle(name: String, title: String) =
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

    /** The URL of the chapter on the website, or else of its series. Extensions without such URLs throw an exception. */
    private fun websiteUrl(source: HttpSource, chapter: SChapter, manga: SManga): JsonElement {
        fun urlOrNull(read: () -> String) = runCatching(read).getOrNull()?.takeIf { it.startsWith("http") }
        return JsonPrimitive(urlOrNull { source.getChapterUrl(chapter) } ?: urlOrNull { source.getMangaUrl(manga) })
    }

    /** Runs [work] again on its own when memory runs out. Extensions that assemble pages from tiles need a lot of it, and several requests run at once. */
    private suspend fun <T> withMemoryRetry(work: suspend () -> T): T =
        try {
            work()
        } catch (e: Throwable) {
            if (generateSequence(e) { it.cause }.take(20).none { it is OutOfMemoryError }) throw e
            memoryRetryLock.withLock {
                System.gc()
                work()
            }
        }
    private val memoryRetryLock = Mutex()

    private suspend fun page(source: HttpSource, page: JsonObject): ByteArray {
        val imagePage = Page(page["index"]!!.jsonPrimitive.int, page.text("url"), page["image"]?.jsonPrimitive?.contentOrNull)
        if (imagePage.imageUrl.isNullOrEmpty()) imagePage.imageUrl = source.getImageUrl(imagePage)
        return source.client.newCall(source.imageRequest(imagePage)).fetchImage()
    }

    /** Runs on the current thread, because OkHttp's dispatcher is limited to five requests per host. Cancelling the coroutine cancels the call. */
    private suspend fun Call.fetchImage(): ByteArray =
        suspendCancellableCoroutine { continuation ->
            continuation.invokeOnCancellation { cancel() }
            continuation.resumeWith(runCatching {
                execute().use {
                    if (!it.isSuccessful) error("HTTP error ${it.code}")
                    it.body.bytes()
                }
            })
        }
}

private fun JsonObject.page() = getValue("page").jsonPrimitive.int
internal fun JsonObject.text(name: String) = getValue(name).jsonPrimitive.content
