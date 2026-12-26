package dev.h82.plaud.example.lynx;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

final class HostSecrets {
  private static final String KEY = "secrets";
  private static final String CIPHER = "AES/GCM/NoPadding";
  private static final int NONCE_BYTES = 12;
  private static final int TAG_BITS = 128;

  private final SharedPreferences values;

  HostSecrets(Context context) {
    values = context.getSharedPreferences("secrets", Context.MODE_PRIVATE);
  }

  String get(String name) throws GeneralSecurityException, IOException {
    String stored = values.getString(name, null);
    if (stored == null) return null;
    byte[] data = Base64.decode(stored, Base64.NO_WRAP);
    Cipher cipher = Cipher.getInstance(CIPHER);
    cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(TAG_BITS, data, 0, NONCE_BYTES));
    cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
    byte[] plain = cipher.doFinal(data, NONCE_BYTES, data.length - NONCE_BYTES);
    return new String(plain, StandardCharsets.UTF_8);
  }

  Void set(String name, String value) throws GeneralSecurityException, IOException {
    Cipher cipher = Cipher.getInstance(CIPHER);
    cipher.init(Cipher.ENCRYPT_MODE, key());
    cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
    byte[] encrypted = cipher.doFinal(value.getBytes(StandardCharsets.UTF_8));
    byte[] data = Arrays.copyOf(cipher.getIV(), NONCE_BYTES + encrypted.length);
    System.arraycopy(encrypted, 0, data, NONCE_BYTES, encrypted.length);
    save(values.edit().putString(name, Base64.encodeToString(data, Base64.NO_WRAP)));
    return null;
  }

  Void remove(String name) throws IOException {
    save(values.edit().remove(name));
    return null;
  }

  private static void save(SharedPreferences.Editor edit) throws IOException {
    if (!edit.commit()) throw new IOException("Could not store a value");
  }

  private static SecretKey key() throws GeneralSecurityException, IOException {
    KeyStore store = KeyStore.getInstance("AndroidKeyStore");
    store.load(null);
    SecretKey key = (SecretKey) store.getKey(KEY, null);
    if (key != null) return key;
    KeyGenerator generator =
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
    int purposes = KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT;
    generator.init(new KeyGenParameterSpec.Builder(KEY, purposes)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .build());
    return generator.generateKey();
  }
}
