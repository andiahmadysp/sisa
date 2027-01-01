package app.sisa.tracker.data

import android.content.Context
import android.util.Base64
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import app.sisa.tracker.BuildConfig
import com.google.crypto.tink.Aead
import com.google.crypto.tink.RegistryConfiguration
import com.google.crypto.tink.aead.AeadConfig
import com.google.crypto.tink.aead.AesGcmKeyManager
import com.google.crypto.tink.integration.android.AndroidKeysetManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext

private val Context.sisaDataStore by preferencesDataStore(name = "sisa_prefs")

data class StoredSession(
    val userId: String?,
    val username: String?,
    val token: String?,
    val serverUrl: String,
    val askBeforeSavingVoice: Boolean,
    val offlineMode: Boolean,
)

data class UpdatePrefs(
    val lastCheckedAtMs: Long,
    val skippedCode: Long,
)

/**
 * Stores session credentials encrypted with Google Tink AES-256-GCM backed by Android Keystore.
 * Replaces the deprecated EncryptedSharedPreferences (see docs/research.md).
 */
class SessionStore(private val context: Context) {
    private val keyUserId = stringPreferencesKey("user_id")
    private val keyUsername = stringPreferencesKey("username")
    private val keyEncryptedToken = stringPreferencesKey("encrypted_token")
    private val keyServerUrl = stringPreferencesKey("server_url")
    private val keyAskVoice = booleanPreferencesKey("ask_before_saving_voice")
    private val keyOfflineMode = booleanPreferencesKey("offline_mode")
    private val keyLastUpdateCheck = longPreferencesKey("last_update_check_at")
    private val keySkippedUpdate = longPreferencesKey("skipped_update_code")

    private val aead: Aead by lazy {
        AeadConfig.register()
        AndroidKeysetManager.Builder()
            .withSharedPref(context, "sisa_tink_keyset", "sisa_master_keyset")
            .withKeyTemplate(AesGcmKeyManager.aes256GcmTemplate())
            .withMasterKeyUri("android-keystore://sisa_master_key")
            .build()
            .keysetHandle
            .getPrimitive(RegistryConfiguration.get(), Aead::class.java)
    }

    @Volatile
    private var cachedCipherToken: String? = null

    @Volatile
    private var cachedPlainToken: String? = null

    val sessionFlow: Flow<StoredSession> = context.sisaDataStore.data.map { prefs ->
        val enc = prefs[keyEncryptedToken]
        val token = when {
            enc.isNullOrBlank() -> null
            enc == cachedCipherToken -> cachedPlainToken
            else -> decrypt(enc).also { plain ->
                cachedCipherToken = enc
                cachedPlainToken = plain
            }
        }
        StoredSession(
            userId = prefs[keyUserId],
            username = prefs[keyUsername],
            token = token,
            serverUrl = prefs[keyServerUrl]?.takeIf { it.isNotBlank() } ?: BuildConfig.DEFAULT_SERVER_URL,
            askBeforeSavingVoice = prefs[keyAskVoice] ?: false,
            offlineMode = prefs[keyOfflineMode] ?: false,
        )
    }.flowOn(Dispatchers.IO)

    suspend fun current(): StoredSession = withContext(Dispatchers.IO) { sessionFlow.first() }

    suspend fun saveSession(
        userId: String,
        username: String,
        token: String,
        serverUrl: String,
    ) {
        val enc = withContext(Dispatchers.IO) { encrypt(token) }
        cachedCipherToken = enc
        cachedPlainToken = token
        context.sisaDataStore.edit { prefs ->
            prefs[keyUserId] = userId
            prefs[keyUsername] = username
            prefs[keyEncryptedToken] = enc
            prefs[keyServerUrl] = serverUrl.trim().trimEnd('/')
            prefs[keyOfflineMode] = false
        }
    }

    suspend fun enableOfflineLocal(username: String = "local") {
        cachedCipherToken = null
        cachedPlainToken = null
        context.sisaDataStore.edit { prefs ->
            prefs[keyUserId] = "local"
            prefs[keyUsername] = username
            prefs.remove(keyEncryptedToken)
            prefs[keyOfflineMode] = true
        }
    }

    suspend fun saveServerUrl(url: String) {
        context.sisaDataStore.edit { prefs ->
            prefs[keyServerUrl] = url.trim().trimEnd('/')
        }
    }

    suspend fun setAskBeforeSavingVoice(enabled: Boolean) {
        context.sisaDataStore.edit { prefs ->
            prefs[keyAskVoice] = enabled
        }
    }

    suspend fun updatePrefs(): UpdatePrefs = withContext(Dispatchers.IO) {
        val prefs = context.sisaDataStore.data.first()
        UpdatePrefs(
            lastCheckedAtMs = prefs[keyLastUpdateCheck] ?: 0L,
            skippedCode = prefs[keySkippedUpdate] ?: 0L,
        )
    }

    suspend fun markUpdateChecked(nowMs: Long) {
        context.sisaDataStore.edit { prefs -> prefs[keyLastUpdateCheck] = nowMs }
    }

    suspend fun skipUpdate(code: Long) {
        context.sisaDataStore.edit { prefs -> prefs[keySkippedUpdate] = code }
    }

    suspend fun clearSession() {
        cachedCipherToken = null
        cachedPlainToken = null
        context.sisaDataStore.edit { prefs ->
            prefs.remove(keyUserId)
            prefs.remove(keyUsername)
            prefs.remove(keyEncryptedToken)
            prefs[keyOfflineMode] = false
        }
    }

    private fun encrypt(plain: String): String {
        val bytes = aead.encrypt(plain.toByteArray(Charsets.UTF_8), ASSOCIATED_DATA)
        return Base64.encodeToString(bytes, Base64.NO_WRAP)
    }

    private fun decrypt(cipherBase64: String): String? = runCatching {
        val raw = Base64.decode(cipherBase64, Base64.NO_WRAP)
        String(aead.decrypt(raw, ASSOCIATED_DATA), Charsets.UTF_8)
    }.getOrNull()

    companion object {
        private val ASSOCIATED_DATA = "sisa-session-v1".toByteArray(Charsets.UTF_8)
    }
}
