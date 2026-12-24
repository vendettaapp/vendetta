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

// Series and chapters in JSON: everything an extension wants back later. `memo` is its own private note.

internal fun describe(manga: SManga) =
    buildJsonObject {
        put("url", manga.url)
        put("title", manga.title)
        put("cover", manga.thumbnail_url)
        memo { manga.memo }
    }

internal fun manga(from: JsonObject): SManga =
    SManga.create().apply {
        url = from.text("url")
        title = from.text("title")
        thumbnail_url = from["cover"]?.jsonPrimitive?.contentOrNull
        from["memo"]?.let { memo = it.jsonObject }
    }

internal fun describe(chapter: SChapter, number: Double) =
    buildJsonObject {
        put("url", chapter.url)
        put("name", chapter.name)
        put("number", chapter.chapter_number)
        put("known", number)
        // Newer extensions name each group apart.
        val groups = try { chapter.scanlators } catch (_: AbstractMethodError) { emptyList() }
        put("group", chapter.scanlator ?: groups.joinToString(" & ").ifEmpty { null })
        if (groups.isNotEmpty()) put("groups", buildJsonArray { groups.forEach { add(it) } })
        put("date", chapter.date_upload)
        memo { chapter.memo }
    }

internal fun chapter(from: JsonObject): SChapter =
    SChapter.create().apply {
        url = from.text("url")
        name = from.text("name")
        chapter_number = from["number"]!!.jsonPrimitive.content.toFloat()
        scanlator = from["group"]?.jsonPrimitive?.contentOrNull
        from["groups"]?.let { names -> scanlators = names.jsonArray.map { it.jsonPrimitive.content } }
        date_upload = from["date"]!!.jsonPrimitive.content.toLong()
        from["memo"]?.let { memo = it.jsonObject }
    }

private fun JsonObjectBuilder.memo(read: () -> JsonObject) {
    // Older extensions bring classes without it.
    val memo = try { read() } catch (_: AbstractMethodError) { return }
    if (memo.isNotEmpty()) put("memo", memo)
}
