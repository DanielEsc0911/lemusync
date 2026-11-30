package io.github.danielesc0911.lemusync

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.lemusync.ForeignException
import uniffi.lemusync.ForeignSecrets

/**
 * Secrets sealed with an AES-256-GCM key that never leaves AndroidKeyStore. One file per
 * secret in `noBackupFilesDir/secrets`, named by the sha256 of the secret's name.
 * File layout: 12-byte IV, then ciphertext and tag. Errors carry fixed codes only.
 */
class KeystoreSecrets(context: Context) : ForeignSecrets {
    private val dir = File(context.noBackupFilesDir, "secrets")

    private inline fun <T> guard(code: String, body: () -> T): T =
        try {
            body()
        } catch (e: ForeignException) {
            throw e
        } catch (_: Throwable) {
            throw ForeignException.Failed(code)
        }

    /** One lock for key creation and every write, so two threads never race a key or a file. */
    private val lock = Any()

    private fun key(): SecretKey = synchronized(lock) {
        val ks = KeyStore.getInstance(PROVIDER).apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return@synchronized it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
                .build(),
        )
        gen.generateKey()
    }

    private fun file(name: String) = File(dir, Names.secretFileName(name))

    override fun get(name: String): String? = guard("secret_get") {
        val raw = try {
            file(name).readBytes()
        } catch (_: java.io.FileNotFoundException) {
            return@guard null
        }
        if (raw.size <= IV_LEN) throw IllegalStateException()
        val c = Cipher.getInstance(TRANSFORM)
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, raw, 0, IV_LEN))
        c.updateAAD(name.toByteArray(Charsets.UTF_8)) // binds the file to its secret name
        String(c.doFinal(raw, IV_LEN, raw.size - IV_LEN), Charsets.UTF_8)
    }

    override fun set(name: String, value: String) = guard("secret_set") {
        synchronized(lock) {
        if (!dir.isDirectory && !dir.mkdirs()) throw IllegalStateException()
        val c = Cipher.getInstance(TRANSFORM)
        c.init(Cipher.ENCRYPT_MODE, key()) // the keystore picks a fresh IV
        c.updateAAD(name.toByteArray(Charsets.UTF_8))
        val out = c.iv + c.doFinal(value.toByteArray(Charsets.UTF_8))
        val target = file(name)
        val tmp = File(dir, target.name + "." + java.util.UUID.randomUUID() + ".tmp")
        java.io.FileOutputStream(tmp).use { s ->
            s.write(out)
            s.fd.sync()
        }
        if (!tmp.renameTo(target)) {
            tmp.delete()
            throw IllegalStateException()
        }
        }
    }

    override fun delete(name: String) = guard("secret_delete") {
        synchronized(lock) {
            val f = file(name)
            if (f.exists() && !f.delete()) throw IllegalStateException()
        }
    }

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "lemusync-secrets"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val IV_LEN = 12
    }
}
