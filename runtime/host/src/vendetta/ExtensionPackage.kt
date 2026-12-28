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

/** Reads an extension's file without running any of its code. */
object ExtensionPackage {
    private val signatureFile = Regex("""META-INF/([^/]+\.(SF|RSA|DSA|EC)|MANIFEST\.MF)""", RegexOption.IGNORE_CASE)

    /** Returns the package and class names from the manifest. Fails unless every entry is signed with [key], the certificate's SHA-256. */
    fun inspect(path: String, key: String): JsonObject =
        JarFile(File(path), true).use { jar ->
            for (entry in jar.entries()) {
                // JarFile only verifies an entry's signature when the entry is read to its end.
                jar.getInputStream(entry).use { it.transferTo(OutputStream.nullOutputStream()) }
                if (!entry.isDirectory && !signatureFile.matches(entry.name) && !entry.isSignedWith(key)) {
                    error("This extension isn't signed by its repository.")
                }
            }
            val manifest = jar.getEntry("AndroidManifest.xml") ?: error("This isn't an extension.")
            val root = Jsoup.parse(jar.getInputStream(manifest), "UTF-8", "", Parser.xmlParser()).selectFirst("manifest")
                ?: error("This isn't an extension.")
            val metadata = root.select("meta-data").associate { it.attr("android:name") to it.attr("android:value") }
            val name = root.attr("package")
            buildJsonObject {
                put("package", name)
                val classes = metadata["tachiyomi.extension.class"] ?: error("This isn't a manga extension.")
                put("class", classes.split(';').joinToString(";") { it.trim().let { c -> if (c.startsWith('.')) name + c else c } })
            }
        }

    private fun JarEntry.isSignedWith(key: String) =
        codeSigners.orEmpty().any { signer ->
            val certificate = signer.signerCertPath.certificates.first().encoded
            MessageDigest.getInstance("SHA-256").digest(certificate).joinToString("") { "%02x".format(it) }.equals(key, ignoreCase = true)
        }
}
