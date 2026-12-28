package party.cleo.vendetta.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel

/** Kept encrypted, with a key that never leaves the device's key store. */
object Secrets {
    private const val STORE = "AndroidKeyStore"
    private const val CIPHER = "AES/GCM/NoPadding"

    private fun file(context: Context) = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)

    /** The key stores of some devices report their problems with the last kind, which no signature mentions. */
    private fun isKeyStoreError(e: Exception) = e is GeneralSecurityException || e is IOException || e is ProviderException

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
        } catch (e: Exception) {
            if (!isKeyStoreError(e)) throw e
            // The key doesn't move to a new device with the file.
            Logbook.add(LogLevel.PROBLEM, LogArea.APP, "A stored login can't be read, so the user has to sign in again: ${e.logText}")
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
        } catch (e: Exception) {
            throw if (isKeyStoreError(e)) CoreException.Internal(T.android.keyStoreRefused(e)) else e
        }
        // Written before this returns, because a renewed login can't be fetched twice.
        if (!file(context).edit().putString(name, stored).commit()) throw CoreException.Internal(T.android.theLoginCouldntBeSaved)
    }
}
