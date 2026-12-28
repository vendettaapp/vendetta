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

/** The objects that an extension exposes to a page's scripts, see `WebView.addJavascriptInterface`. */
internal class ScriptObjects {
    private val objects = ConcurrentHashMap<String, Any>()

    fun add(name: String, target: Any) { objects[name] = target }
    fun remove(name: String) { objects.remove(name) }

    /** Lists the methods of each object, and for each method whether it returns a value that the script waits for. */
    fun describe() = buildJsonObject {
        for ((name, target) in objects) put(name, buildJsonObject { exposedMethods(target).forEach { put(it.name, it.returnType != Void.TYPE) } })
    }

    /** Only methods with the annotation, as on Android, because any script on the site can call them. */
    private fun exposedMethods(target: Any): List<Method> =
        target.javaClass.methods.filter { it.isAnnotationPresent(JavascriptInterface::class.java) }

    fun call(name: String, function: String, arguments: JsonArray): JsonElement {
        val target = objects[name] ?: return JsonNull
        val method = exposedMethods(target).firstOrNull { it.name == function && it.parameterCount == arguments.size } ?: return JsonNull
        method.isAccessible = true
        val converted = method.parameterTypes.zip(arguments) { type, argument -> convert(argument, type) }
        return when (val result = method.invoke(target, *converted.toTypedArray())) {
            is Boolean -> JsonPrimitive(result)
            is Number -> JsonPrimitive(result)
            null, Unit -> JsonNull
            else -> JsonPrimitive(result.toString())
        }
    }

    private fun convert(value: JsonElement, type: Class<*>): Any? {
        val content = (value as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content
        return when (type) {
            java.lang.Boolean.TYPE -> content == "true"
            Integer.TYPE -> content?.toDoubleOrNull()?.toInt() ?: 0
            java.lang.Long.TYPE -> content?.toDoubleOrNull()?.toLong() ?: 0L
            java.lang.Float.TYPE -> content?.toFloatOrNull() ?: 0f
            java.lang.Double.TYPE -> content?.toDoubleOrNull() ?: 0.0
            String::class.java -> content ?: value.takeIf { it !is JsonNull }?.toString()
            else -> null
        }
    }
}
