package vendetta

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.jsoup.Jsoup
import org.jsoup.parser.Parser
import java.io.File
import java.io.OutputStream
import java.security.MessageDigest
import java.util.jar.JarEntry
import java.util.jar.JarFile

/** An extension's file, before anything in it runs. */
object Package {
    private val signature = Regex("""META-INF/([^/]+\.(SF|RSA|DSA|EC)|MANIFEST\.MF)""", RegexOption.IGNORE_CASE)

    /** What its manifest says, after checking that every part was signed with [key], the certificate's SHA-256. */
    fun inspect(path: String, key: String): JsonObject =
        JarFile(File(path), true).use { jar ->
            for (entry in jar.entries()) {
                // Reading an entry to its end is what checks it.
                jar.getInputStream(entry).use { it.transferTo(OutputStream.nullOutputStream()) }
                if (!entry.isDirectory && !signature.matches(entry.name) && !entry.isSignedWith(key)) {
                    error("This extension isn't signed by its repository.")
                }
            }
            val manifest = jar.getEntry("AndroidManifest.xml") ?: error("This isn't an extension.")
            val root = Jsoup.parse(jar.getInputStream(manifest), "UTF-8", "", Parser.xmlParser()).selectFirst("manifest")
                ?: error("This isn't an extension.")
            val notes = root.select("meta-data").associate { it.attr("android:name") to it.attr("android:value") }
            val name = root.attr("package")
            buildJsonObject {
                put("package", name)
                val classes = notes["tachiyomi.extension.class"] ?: error("This isn't a manga extension.")
                put("class", classes.split(';').joinToString(";") { it.trim().let { c -> if (c.startsWith('.')) name + c else c } })
            }
        }

    private fun JarEntry.isSignedWith(key: String) =
        codeSigners.orEmpty().any { signer ->
            val certificate = signer.signerCertPath.certificates.first().encoded
            MessageDigest.getInstance("SHA-256").digest(certificate).joinToString("") { "%02x".format(it) }.equals(key, ignoreCase = true)
        }
}
