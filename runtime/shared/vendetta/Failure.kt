package vendetta

import java.io.IOException

/** Tells the app that a site wants to check on the user. The app shows the page; nothing here tries to answer it. */
class SiteCheckException(val url: String) : IOException("The site wants to check on you")

/** What went wrong in a source, for the user. */
internal class Failure(error: Throwable) {
    private val causes = generateSequence(error) { it.cause }.take(20).toList()

    /** The page of a site that wants to check on the user. */
    val check = causes.firstNotNullOfOrNull { it as? SiteCheckException }?.url
    val isOffline = causes.any { it is java.net.UnknownHostException || it is java.net.ConnectException }
    val reason: String

    init {
        // Bugs in a source or in this host say little without the place. Often something else wraps them.
        val bug = causes.firstOrNull { it is LinkageError || it is NullPointerException || it is ClassCastException }
        val place = (bug ?: error).stackTrace.firstOrNull().takeIf { bug != null || error.message.isNullOrBlank() }
        // The answer wasn't encrypted at all, which means that it came from something in between.
        val signs = listOf("Unsupported or unrecognized", "Unable to parse TLS packet header")
        val isBlocked = causes.any { it is javax.net.ssl.SSLException && signs.any { sign -> it.message?.startsWith(sign) == true } }
        reason =
            if (isBlocked) "This network seems to block the site. Try another network, or another mirror if the source's settings have one."
            else listOfNotNull(error.message?.ifBlank { null } ?: (bug ?: error).javaClass.simpleName, place?.let { "($it)" }).joinToString(" ")
    }
}
