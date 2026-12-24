package party.cleo.vendetta.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import party.cleo.vendetta.core.CoreException

/** Kept encrypted, with a key that never leaves the device's key store. */
object Secrets {
    private const val STORE = "AndroidKeyStore"
    private const val CIPHER = "AES/GCM/NoPadding"

    private fun file(context: Context) = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        (KeyStore.getInstance(STORE).apply { load(null) }.getKey("secrets", null) as SecretKey?)?.let { return it }
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val wanted = KeyGenParameterSpec.Builder("secrets", purposes)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(wanted) }.generateKey()
    }

    @Synchronized
    fun get(context: Context, name: String): String? {
        val (nonce, body) = file(context).getString(name, null)?.split(' ')?.map { Base64.decode(it, Base64.NO_WRAP) } ?: return null
        return try {
            Cipher.getInstance(CIPHER).run {
                init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, nonce))
                doFinal(body).decodeToString()
            }
        } catch (e: java.security.GeneralSecurityException) {
            // The key doesn't move to a new device with the file.
            Logbook.add("couldn't read $name: $e")
            null
        }
    }

    @Synchronized
    fun set(context: Context, name: String, value: String?) {
        val stored = try {
            value?.let {
                Cipher.getInstance(CIPHER).run {
                    init(Cipher.ENCRYPT_MODE, key())
                    listOf(iv, doFinal(it.encodeToByteArray())).joinToString(" ") { part -> Base64.encodeToString(part, Base64.NO_WRAP) }
                }
            }
        } catch (e: java.security.GeneralSecurityException) {
            throw CoreException.Internal(T.android.keyStoreRefused(e))
        }
        // Written before this returns, because a renewed login can't be fetched twice.
        if (!file(context).edit().putString(name, stored).commit()) throw CoreException.Internal(T.android.theLoginCouldntBeSaved)
    }
}
