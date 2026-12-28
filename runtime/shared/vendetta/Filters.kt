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

/** Applies the user's choices. The path of a change has the index of its filter, then for a group the index in that group, and so on. */
internal fun applyChanges(filters: List<Filter<*>>, changes: List<JsonElement>) {
    for (change in changes) {
        val path = change.jsonObject["path"]!!.jsonArray.map { it.jsonPrimitive.int }
        val filter = path.drop(1).fold(filters[path[0]]) { group, index -> (group.state as List<*>)[index] as Filter<*> }
        setState(filter, change.jsonObject["state"]!!)
    }
}

private fun setState(filter: Filter<*>, state: JsonElement) {
    when (filter) {
        is Filter.Select<*> -> filter.state = state.jsonPrimitive.int
        is Filter.Text -> filter.state = state.jsonPrimitive.content
        is Filter.CheckBox -> filter.state = state.jsonPrimitive.boolean
        is Filter.TriState -> filter.state = state.jsonPrimitive.int
        is Filter.Sort -> filter.state = state.jsonObject.let { Filter.Sort.Selection(it["index"]!!.jsonPrimitive.int, it["ascending"]!!.jsonPrimitive.boolean) }
        else -> error("The source's filters changed. Open them again.")
    }
}

/** Lists the filters as JSON. Headers and separators are included, because filters are identified by their index. */
internal fun filtersToJson(filters: List<*>): JsonElement =
    buildJsonArray {
        for (filter in filters) {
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
                    is Filter.Group<*> -> { put("type", "Group"); put("filters", filtersToJson(filter.state)) }
                    else -> put("type", "Separator")
                }
            })
        }
    }
