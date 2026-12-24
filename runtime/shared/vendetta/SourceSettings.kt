package vendetta

import androidx.preference.EditTextPreference
import androidx.preference.ListPreference
import androidx.preference.MultiSelectListPreference
import androidx.preference.Preference
import androidx.preference.TwoStatePreference
import eu.kanade.tachiyomi.source.Source
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

// What a source lets the user set, for `Requests`. Its preferences themselves come from each platform's `preferences`.

internal fun settings(source: Source): JsonElement =
    buildJsonArray {
        preferences(source).forEachIndexed { position, setting ->
            if (setting.isShown) add(describe(setting, position))
        }
    }

private fun describe(setting: Preference, position: Int) =
    buildJsonObject {
        put("position", position)
        put("title", setting.title?.toString())
        put("summary", setting.summary?.toString())
        put("enabled", setting.isEnabled)
        val value = setting.current
        when (setting) {
            is TwoStatePreference -> put("on", value as? Boolean ?: false)
            is EditTextPreference -> {
                put("text", value?.toString() ?: "")
                put("hint", setting.dialogMessage?.toString())
            }
            is ListPreference -> {
                put("choice", value?.toString())
                options(setting.entries, setting.entryValues)
            }
            is MultiSelectListPreference -> {
                put("choices", buildJsonArray { (value as? Collection<*>).orEmpty().forEach { add(it.toString()) } })
                options(setting.entries, setting.entryValues)
            }
        }
    }

private fun JsonObjectBuilder.options(titles: Array<CharSequence>?, values: Array<CharSequence>?) {
    put("options", buildJsonArray {
        values.orEmpty().zip(titles.orEmpty()) { value, title ->
            add(buildJsonObject {
                put("value", value.toString())
                put("title", title.toString())
            })
        }
    })
}

internal fun change(source: Source, position: Int, value: JsonElement): JsonElement {
    val setting = preferences(source)[position]
    val new: Any = when (setting) {
        is TwoStatePreference -> value.jsonPrimitive.boolean
        is MultiSelectListPreference -> value.jsonArray.map { it.jsonPrimitive.content }.toSet()
        else -> value.jsonPrimitive.content
    }
    if (setting.callChangeListener(new)) setting.save(new)
    return settings(source)
}
