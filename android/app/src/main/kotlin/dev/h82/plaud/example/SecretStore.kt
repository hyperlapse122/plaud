package dev.h82.plaud.example

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.io.FileNotFoundException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal interface AccountStore {
    fun read(): ByteArray?
    fun write(data: ByteArray)
    fun clear()
}

internal class SecretStore(context: Context) : AccountStore {
    private val encrypted = AtomicFile(File(context.noBackupFilesDir, "plaud-account"))
    private val alias = "dev.h82.plaud.example.account"
    private val keyStore get() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    override fun read(): ByteArray? {
        val bytes = try {
            encrypted.readFully()
        } catch (_: FileNotFoundException) {
            return null
        }
        check(bytes.size >= 1 + NONCE_SIZE + TAG_BITS / 8 && bytes[0] == FORMAT_VERSION) {
            "The stored account has an unsupported format."
        }
        val key = checkNotNull(keyStore.getKey(alias, null) as? SecretKey) { "The account's keystore key is unavailable." }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        val nonce = GCMParameterSpec(TAG_BITS, bytes, 1, NONCE_SIZE)
        cipher.init(Cipher.DECRYPT_MODE, key, nonce)
        return cipher.doFinal(bytes, 1 + NONCE_SIZE, bytes.size - 1 - NONCE_SIZE)
    }

    override fun write(data: ByteArray) {
        val key = keyStore.getKey(alias, null) as? SecretKey ?: createKey()
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        check(cipher.iv.size == NONCE_SIZE)
        val sealed = byteArrayOf(FORMAT_VERSION) + cipher.iv + cipher.doFinal(data)
        val stream = encrypted.startWrite()
        try {
            stream.write(sealed)
            encrypted.finishWrite(stream)
        } catch (error: Exception) {
            encrypted.failWrite(stream)
            throw error
        }
    }

    override fun clear() {
        keyStore.deleteEntry(alias)
        encrypted.delete()
    }

    private fun createKey(): SecretKey =
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(
                KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .build(),
            )
        }.generateKey()

    private companion object {
        const val FORMAT_VERSION: Byte = 1
        const val NONCE_SIZE = 12
        const val TAG_BITS = 128
        const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}
