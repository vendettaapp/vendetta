package vendetta

import eu.kanade.tachiyomi.source.model.Filter
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.add
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

/** Fills in what the user chose. Each of the [changes] says where its filter is: its place, then its place in that group, and so on. */
internal fun choose(filters: List<Filter<*>>, changes: List<JsonElement>) {
    for (change in changes) {
        val path = change.jsonObject["path"]!!.jsonArray.map { it.jsonPrimitive.int }
        set(path.drop(1).fold(filters[path[0]]) { group, place -> (group.state as List<*>)[place] as Filter<*> }, change.jsonObject["state"]!!)
    }
}

private fun set(filter: Filter<*>, to: JsonElement) {
    when (filter) {
        is Filter.Select<*> -> filter.state = to.jsonPrimitive.int
        is Filter.Text -> filter.state = to.jsonPrimitive.content
        is Filter.CheckBox -> filter.state = to.jsonPrimitive.boolean
        is Filter.TriState -> filter.state = to.jsonPrimitive.int
        is Filter.Sort -> filter.state = to.jsonObject.let { Filter.Sort.Selection(it["index"]!!.jsonPrimitive.int, it["ascending"]!!.jsonPrimitive.boolean) }
        else -> error("The source's filters changed. Open them again.")
    }
}

/** Each is known by its place, so the ones nobody can set are in the list too. */
internal fun filters(all: List<*>): JsonElement =
    buildJsonArray {
        for (filter in all) {
            add(buildJsonObject {
                put("name", (filter as? Filter<*>)?.name.orEmpty())
                fun names(values: Array<*>) = put("values", buildJsonArray { values.forEach { add(it.toString()) } })
                when (filter) {
                    is Filter.Header -> put("type", "Header")
                    is Filter.Select<*> -> { put("type", "Select"); names(filter.values); put("state", filter.state) }
                    is Filter.Text -> put("type", "Text")
                    is Filter.CheckBox -> { put("type", "CheckBox"); put("state", filter.state) }
                    is Filter.TriState -> put("type", "TriState")
                    is Filter.Sort -> {
                        put("type", "Sort")
                        names(filter.values)
                        filter.state?.let { put("state", buildJsonObject { put("index", it.index); put("ascending", it.ascending) }) }
                    }
                    is Filter.Group<*> -> { put("type", "Group"); put("filters", filters(filter.state)) }
                    else -> put("type", "Separator")
                }
            })
        }
    }
