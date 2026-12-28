package vendetta

import eu.kanade.tachiyomi.source.model.SChapter
import eu.kanade.tachiyomi.source.model.SManga
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

// Converts series and chapters to JSON and back, with every field that extensions need later. `memo` is private data of the extension.

internal fun toJson(manga: SManga) =
    buildJsonObject {
        put("url", manga.url)
        put("title", manga.title)
        put("cover", manga.thumbnail_url)
        memo { manga.memo }
    }

internal fun parseManga(json: JsonObject): SManga =
    SManga.create().apply {
        url = json.text("url")
        title = json.text("title")
        thumbnail_url = json["cover"]?.jsonPrimitive?.contentOrNull
        json["memo"]?.let { memo = it.jsonObject }
    }

/** [number] is the chapter number that the app uses, which may come from the chapter's name. */
internal fun toJson(chapter: SChapter, number: Double) =
    buildJsonObject {
        put("url", chapter.url)
        put("name", chapter.name)
        put("number", chapter.chapter_number)
        put("known", number)
        // Newer extensions list the scanlation groups separately.
        val groups = try { chapter.scanlators } catch (_: AbstractMethodError) { emptyList() }
        put("group", chapter.scanlator ?: groups.joinToString(" & ").ifEmpty { null })
        if (groups.isNotEmpty()) put("groups", buildJsonArray { groups.forEach { add(it) } })
        put("date", chapter.date_upload)
        memo { chapter.memo }
    }

internal fun parseChapter(json: JsonObject): SChapter =
    SChapter.create().apply {
        url = json.text("url")
        name = json.text("name")
        chapter_number = json["number"]!!.jsonPrimitive.content.toFloat()
        scanlator = json["group"]?.jsonPrimitive?.contentOrNull
        json["groups"]?.let { names -> scanlators = names.jsonArray.map { it.jsonPrimitive.content } }
        date_upload = json["date"]!!.jsonPrimitive.content.toLong()
        json["memo"]?.let { memo = it.jsonObject }
    }

private fun JsonObjectBuilder.memo(read: () -> JsonObject) {
    // Classes of older extensions don't implement the property.
    val memo = try { read() } catch (_: AbstractMethodError) { return }
    if (memo.isNotEmpty()) put("memo", memo)
}
