package vendetta

import java.io.EOFException
import java.io.IOException
import java.io.InterruptedIOException
import java.net.SocketException
import java.net.UnknownHostException
import javax.net.ssl.SSLException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** A site responded with a check that the user has to complete. The app shows the page at [url]; nothing here tries to complete it. */
class SiteCheckException(val url: String) : IOException("The site wants to check on you")

/** Describes an error in a source as JSON for `parse_source_error` in the core, which chooses the message for the user. */
internal class Failure(error: Throwable) {
    private val causes = generateSequence(error) { it.cause }.take(20).toList()

    /** The URL of the page with a site's check. */
    private val check = causes.firstNotNullOfOrNull { it as? SiteCheckException }?.url
    /** Sources and their libraries only report the status in this form in the message. */
    private val status = causes.firstNotNullOfOrNull { Regex("HTTP error (\\d{3})").find(it.message.orEmpty()) }?.groupValues?.get(1)?.toInt()
    private val kind = when {
        // The response to an HTTPS request wasn't encrypted, so it came from a proxy or a filter in the network.
        causes.any { it is SSLException && plainTextMessages.any { prefix -> it.message?.startsWith(prefix) == true } } -> "blocked"
        causes.any { it is OutOfMemoryError } -> "memory"
        causes.any {
            it is UnknownHostException || it is SocketException || it is InterruptedIOException || it is EOFException || it is SSLException ||
                it is TimeoutCancellationException || it.javaClass.name.startsWith("okhttp3.internal")
        } -> "silent"
        causes.any {
            it is LinkageError || it is ClassNotFoundException || it is NullPointerException || it is ClassCastException || it is IndexOutOfBoundsException ||
                it is NoSuchElementException || it is NumberFormatException || it is UninitializedPropertyAccessException ||
                parserPackages.any { name -> it.javaClass.name.startsWith(name) }
        } -> "broken"
        else -> null
    }
    private val reason: String

    init {
        // The message of a bug in a source or in the host says little without its location. Often another exception wraps it.
        val bug = causes.firstOrNull { it is LinkageError || it is NullPointerException || it is ClassCastException }
        val location = (bug ?: error).stackTrace.firstOrNull().takeIf { bug != null || error.message.isNullOrBlank() }
        reason = listOfNotNull(error.message?.ifBlank { null } ?: (bug ?: error).javaClass.simpleName, location?.let { "($it)" }).joinToString(" ")
    }

    val json = buildJsonObject {
        put("check", check)
        put("status", status)
        put("kind", kind)
        put("reason", reason)
    }

    private companion object {
        val plainTextMessages = listOf("Unsupported or unrecognized", "Unable to parse TLS packet header")
        /** Packages whose exceptions mean that a response has another format than expected. */
        val parserPackages = listOf("kotlinx.serialization.", "org.json.", "com.google.gson.", "org.jsoup.")
    }
}
