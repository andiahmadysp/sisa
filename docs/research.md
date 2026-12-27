# Sisa Technical Research Notes

Updated: 2026-12-27

## Stack & Pinned Versions

| Layer | Choice | Version | Notes |
|---|---|---|---|
| Rust toolchain | stable | 1.100.1 | Meets MSRV for SQLx 0.9 (1.94+) and Argon2 0.6 (1.87+) |
| FFI bridge | `uniffi` | `=0.33.0` | Pinned per PRD risk table; library-first proc-macro generation, JNA `5.19.1@aar` |
| Phone SQLite | `rusqlite` | `0.44` (bundled) | Owned inside `core`, WAL mode, foreign keys on |
| Server HTTP | `axum` | `0.8` | Plus `tokio`, `tower-http` |
| Server SQLite | `sqlx` | `0.9` | WAL mode, `SqlSafeStr` requires `&'static str` or `QueryBuilder` |
| Password hash | `argon2` | `0.6` | Feature `password-hash` (renamed from `simple`); Argon2id >= 19 MiB, t=2, p=1 |
| Core HTTP client | `reqwest` | `0.13` | `rustls` TLS (no OpenSSL cross-compile pain on Android) |
| Android AGP | `com.android.application` | `9.0.1` | Requires Gradle 9.1.0+ and JDK 17/21/25 (not JDK 27 unless Gradle 9.8+) |
| Kotlin | `org.jetbrains.kotlin.*` | `2.5.0` | Compose compiler plugin 2.5.0 |
| Compose BOM | `androidx.compose:compose-bom` | `2026.04.01` | Compose 1.11, matches `compileSdk 36` + AGP `9.0.1` (`2026.08+` requires `compileSdk 37` + AGP `9.1.0`) |
| Secure token storage | Jetpack DataStore + Google Tink | `tink-android:1.24.0` | Replaces deprecated `EncryptedSharedPreferences`; AES-256-GCM backed by Android Keystore |
| Native alignment | NDK 28+ linker flag | `-Wl,-z,max-page-size=16384` | Required for 16KB page-size devices (Android 15/16+) |

## Key Implementation Decisions

1. **Encrypted token storage:** `androidx.security:security-crypto` (`EncryptedSharedPreferences`) is deprecated due to OEM keyset corruption crashes and main-thread blocking. Sisa uses Jetpack Preferences DataStore plus Google Tink `AndroidKeysetManager` (`AES256_GCM`, `android-keystore://sisa_master_key`) with `android:allowBackup="false"` and `dataExtractionRules` excluding backup/transfer.
2. **On-device speech (`id-ID`, API 33+):**
   - Check `SpeechRecognizer.isOnDeviceRecognitionAvailable(context)` first.
   - Create via `SpeechRecognizer.createOnDeviceSpeechRecognizer(context)`.
   - Call `checkRecognitionSupport(intent, mainExecutor, callback)` and distinguish `installedOnDeviceLanguages`, `pendingOnDeviceLanguages`, and `supportedOnDeviceLanguages` (trigger `triggerModelDownload` only when supported and not installed/pending).
   - Pass frequent entry names via `RecognizerIntent.EXTRA_BIASING_STRINGS`.
   - Always invoke `destroy()` when stopping/leaving or app pauses; never store or transmit audio.
   - Check `RECORD_AUDIO` permission before listening; handle denied/permanently denied cleanly without modal error dialogs.
3. **Android JDK compatibility:** Host Homebrew currently has `openjdk` 27; Gradle 9.1.0 / AGP 9.0.1 supports JDK 17/21/25. Install `openjdk@21` (or pin `JAVA_HOME` to JDK 21) for reliable AGP + Kotlin + Compose builds.
4. **Timezone & period arithmetic:** Asia/Jakarta (WIB, UTC+7, no DST since 1964). Use exact fixed offset `+07:00` in `core` for deterministic local date boundaries on both Android (no tzdata dependency issues) and Linux containers.
5. **Sync & LWW conflict handling:**
   - All synced tables carry `updated_at` (RFC 3339 UTC timestamp with millisecond precision) and soft delete `deleted_at` where applicable.
   - Server assigns monotonic `server_seq` per row mutation across synced tables using a single `sync_state` counter inside the SQLite transaction.
   - Client pulls rows with `server_seq > since_seq` and pushes local dirty rows; server applies LWW (`incoming.updated_at >= existing.updated_at`) and skips no-op duplicates so retries are idempotent.
   - Recurring bill entries derive a deterministic UUIDv5 from `(user_id, rule_id, period_date)` so double generation is impossible.
6. **Budget period snapshots:** Editing the current month's cap, buffer, or fixed bills creates/updates an effective period record (`period_settings` keyed by `(user_id, period_key)`) and recurring rules track `effective_from` / `paused_at`, so past months keep their original numbers untouched.
7. **Fonts:** Bundle `Bricolage Grotesque` (variable/static TTF) and `Plus Jakarta Sans` (variable/static TTF) in `android/app/src/main/res/font/` from the official Google Fonts / upstream GitHub mirrors.

## Primary References

- UniFFI: https://github.com/mozilla/uniffi-rs
- Tink Android: https://github.com/tink-crypto/tink-java
- Android SpeechRecognizer: https://developer.android.com/reference/android/speech/SpeechRecognizer
- AGP / Gradle compatibility: https://developer.android.com/build/releases/gradle-plugin
- SQLx 0.9: https://sqlx.dev/
- Argon2 0.6: https://github.com/RustCrypto/password-hashes
- Bricolage Grotesque: https://github.com/ateliertriay/bricolage
- Plus Jakarta Sans: https://github.com/tokotype/PlusJakartaSans
