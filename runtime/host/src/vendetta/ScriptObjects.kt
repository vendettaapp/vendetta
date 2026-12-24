package vendetta

import android.webkit.JavascriptInterface
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import java.lang.reflect.Method
import java.util.concurrent.ConcurrentHashMap

/** What an extension gives a page's scripts to call. */
internal class ScriptObjects {
    private val objects = ConcurrentHashMap<String, Any>()

    fun add(name: String, target: Any) { objects[name] = target }
    fun remove(name: String) { objects.remove(name) }

    /** The names of the functions, and whether a script waits for what each gives back. */
    fun describe() = buildJsonObject {
        for ((name, target) in objects) put(name, buildJsonObject { exposed(target).forEach { put(it.name, it.returnType != Void.TYPE) } })
    }

    /** Only what is marked for it, as on Android: these are calls that any script of the site can make. */
    private fun exposed(target: Any): List<Method> =
        target.javaClass.methods.filter { it.isAnnotationPresent(JavascriptInterface::class.java) }

    fun call(name: String, function: String, values: JsonArray): JsonElement {
        val target = objects[name] ?: return JsonNull
        val method = exposed(target).firstOrNull { it.name == function && it.parameterCount == values.size } ?: return JsonNull
        method.isAccessible = true
        val given = method.parameterTypes.zip(values) { type, value -> value(type, value) }
        return when (val result = method.invoke(target, *given.toTypedArray())) {
            is Boolean -> JsonPrimitive(result)
            is Number -> JsonPrimitive(result)
            null, Unit -> JsonNull
            else -> JsonPrimitive(result.toString())
        }
    }

    private fun value(type: Class<*>, value: JsonElement): Any? {
        val plain = (value as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content
        return when (type) {
            java.lang.Boolean.TYPE -> plain == "true"
            Integer.TYPE -> plain?.toDoubleOrNull()?.toInt() ?: 0
            java.lang.Long.TYPE -> plain?.toDoubleOrNull()?.toLong() ?: 0L
            java.lang.Float.TYPE -> plain?.toFloatOrNull() ?: 0f
            java.lang.Double.TYPE -> plain?.toDoubleOrNull() ?: 0.0
            String::class.java -> plain ?: value.takeIf { it !is JsonNull }?.toString()
            else -> null
        }
    }
}
