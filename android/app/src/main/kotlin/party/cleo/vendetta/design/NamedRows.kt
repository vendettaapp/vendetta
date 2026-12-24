package party.cleo.vendetta.design

import party.cleo.vendetta.core.Collection
import party.cleo.vendetta.core.Comment

// Entries that a tracker listed have no ids, and by their place alone, what was opened in one would stay open
// in whatever takes that place when the list is sorted differently.

/** A name for each, after what tells them apart. Those that are the same are counted. */
fun <T> List<T>.names(parts: (T) -> List<String?>): List<String> {
    val known = mutableMapOf<String, Int>()
    return map { value ->
        val name = parts(value).joinToString("\n") { it.orEmpty() }
        val count = (known[name] ?: 0) + 1
        known[name] = count
        "$count $name"
    }
}

val Comment.name get() = listOf(author, createdAt, text.take(60))
val Collection.name get() = listOf(title, author, createdAt)
