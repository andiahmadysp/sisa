# Sisa

[![CI](https://github.com/andiahmadysp/sisa/actions/workflows/ci.yml/badge.svg)](https://github.com/andiahmadysp/sisa/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-12604F.svg)](LICENSE)
![Platform: Android 13+](https://img.shields.io/badge/Android-13%2B%20(API%2033%2B)-12604F.svg)
![Core: Rust](https://img.shields.io/badge/Core-Rust%20%2B%20UniFFI-12604F.svg)

A calm, minimalist, offline-first Android spending tracker that answers one question:

> **How much can I still spend today?**

Instead of cluttered dashboards, ads, or manual forms, type **`kopi 18`** (or speak in Indonesian) and watch your daily remaining budget and liquid tank update instantly.

---

## Highlights

- **Single-glance daily budget** — Animated `Canvas` water tank shows what remains today (`Fine`, `Low`, `Over`, `Over month`), automatically rolling unspent money forward into tomorrow's limit.
- **Fast Indonesian text & voice input** — Natural parsing (`kopi 18`, `mie ayam 25,6`, `satu juta koma lima`) with on-device `id-ID` `SpeechRecognizer` and a static Android Quick Tap `Speak` shortcut.
- **Unified Input + Budget Meter card** — Floats above a GPU-accelerated frosted blur overlay (`Haze`, 0.5x downscaled) showing the item, budget meter bar (with overflow segment), `Today` / `Tomorrow` / `Days left` summary, and an embedded pill input.
- **Offline-first Rust core** — Shared engine (`core/`) handles money math, compile-time 1,300-keyword categorizer, user rule learning, local SQLite (WAL), and last-write-wins sync over UniFFI.
- **Clean History & filtering** — Virtualized single-row `LazyColumn`, zero-FFI rupiah formatting while scrolling, 1-row toolbar (`Search`, `Export`, `Filter` with badge, `By day` ↔ `By name` toggle), payday-aligned **Budget cycle** presets, category filter, and a themed native Material 3 `DateRangePicker`.
- **Spending report & Excel export** — Totals and categories for one month, several months, a year or any dates, and an `.xlsx` export with options for period, categories, name, amount and sheets.
- **Self-hostable & private** — Optional Rust Axum + SQLite sync server (`server/`) with Argon2id auth, rate-limit lockout, 90-day sliding hashed sessions, OWASP-safe RFC 4180 CSV export, Docker Compose, Caddy TLS, and online SQLite backup scripts. Zero analytics, zero ads, works 100% offline.

---

## Architecture

```text
sisa/
├── core/       # Shared Rust library (no server deps when default-features = false)
│   ├── build.rs        # Compile-time sorted 1,297-key category seed table
│   └── src/            # money, parser, categories, budget, export, storage (SQLite WAL), sync, ffi
├── server/     # Rust Axum API + SQLite (WAL) + migrations + admin CLI
├── android/    # Kotlin + Jetpack Compose + Material 3 + Haze + Tink DataStore + UniFFI
├── deploy/     # Online SQLite backup & restore scripts (integrity check, rclone-ready)
└── docs/       # PRD, category seed CSV, screen specs, and research notes
```

```mermaid
flowchart LR
    UI["Android App (Compose + Material 3)"] -->|"UniFFI (arm64-v8a / x86_64)"| Core["sisa_core (Rust)"]
    Core --> LocalDB[("Local SQLite (WAL)")]
    Core -->|"HTTPS POST /sync (LWW)"| API["sisa_server (Axum)"]
    API --> ServerDB[("Server SQLite (WAL)")]
```

---

## Quick Start

### Prerequisites

- **Rust** stable toolchain (`rustfmt`, `clippy`)
- **Android** (only to build the APK): JDK 21, Android SDK 36, NDK `28.2+`, `cargo-ndk`, and Rust targets `aarch64-linux-android` (plus `x86_64-linux-android` for emulators)

### 1. Run Rust checks & tests

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### 2. Run the optional sync server locally

Migrations always run first:

```bash
export DATABASE_URL=sqlite://data/sisa.db
cargo run -p sisa_server -- migrate
cargo run -p sisa_server -- admin create-user <username> "<strong-password>"
cargo run -p sisa_server -- serve
```

> If you have your own historical SQL dump, load it after `migrate` with:
> `cargo run -p sisa_server -- admin import-history /path/to/history.sql`
> Never commit databases, CSV exports, `.env`, keystores, or `docs/expense_history.sql`.

### 3. Build the Android APK

```bash
# Build Rust shared libraries (16 KB page-aligned) + UniFFI Kotlin bindings
bash android/build-rust.sh

# Optional: build arm64 only for faster local iteration on physical phones
SISA_ONLY_ARM64=1 bash android/build-rust.sh

# Build & run unit tests
cd android
./gradlew assembleDebug testDebugUnitTest
```

Release builds (`isMinifyEnabled = true`, `isShrinkResources = true`, strictly HTTPS-only) are configured via environment variables:

```bash
SISA_KEYSTORE_FILE=/path/to/release.keystore \
SISA_KEYSTORE_PASSWORD="<store-password>" \
SISA_KEY_ALIAS="<alias>" \
SISA_KEY_PASSWORD="<key-password>" \
SISA_DEFAULT_SERVER_URL="https://sisa.example.com" \
./android/gradlew -p android assembleRelease
```

*(You can also tap **Use offline on this phone** on the login screen without running any server.)*

---

## Releases and App Updates

The app asks your own server for `GET /releases/latest` when it opens (at most every 12 hours) and from **Settings → App updates**. A newer `SISA_LATEST_VERSION_CODE` opens an update sheet with the notes and a download link. **Later** keeps it quiet until an even newer version ships. The app never installs anything itself: the link opens in the browser and Android asks before installing.

Android only installs an update signed with the same key as the installed app. Always publish release-signed APKs.

To cut a release:

1. Raise `versionCode` and `versionName` in `android/app/build.gradle.kts` and `version` in `Cargo.toml`. All three must agree with the tag.
2. Merge to `main`, then push a tag: `git tag v0.2.0 && git push origin v0.2.0`.
3. `.github/workflows/release.yml` builds the signed APK (using the `SISA_KEYSTORE_*` secrets), attaches it and its SHA-256 to a GitHub release, and prints the three server settings in the run summary.
4. Put `SISA_LATEST_VERSION`, `SISA_LATEST_VERSION_CODE`, `SISA_LATEST_APK_URL` (and optionally `SISA_LATEST_NOTES`) in the server `.env` and recreate the `sisa` container.

---

## Self-Hosting

### Standalone VPS (Docker Compose + Caddy)

```bash
SISA_DOMAIN=sisa.example.com docker compose up -d --build
```

### Standalone Staging Auto-Deploy (`dev` branch)

Pushing to `dev` runs `.github/workflows/deploy-staging.yml` (Rust checks → GHCR image → SSH deploy to `/opt/sisa` using `compose.staging.yaml` with a one-shot `migrate` service and bundled Caddy auto-HTTPS). Copy `.env.example` to `/opt/sisa/.env` (set `SISA_DOMAIN`, e.g. `sisa.34-123-45-67.sslip.io`) and configure the `staging` GitHub environment secrets (`STAGING_HOST`, `STAGING_USER`, `STAGING_SSH_KEY`).

Nightly online SQLite backup (with integrity check & 30-day retention):

```bash
DB_PATH=/data/sisa.db BACKUP_DIR=/backups OFFSITE_REMOTE=r2:sisa-backups ./deploy/backup.sh
```

---

## Security & Privacy

- Release APKs enforce **HTTPS-only** (`network_security_config.xml` allowing cleartext HTTP exists strictly under `android/app/src/debug/`).
- Session tokens are stored on-device with **Google Tink AES-256-GCM + Jetpack DataStore**.
- Passwords are hashed server-side with **Argon2id** off the async runtime (`spawn_blocking`), with atomic lockout and sliding hashed sessions.
- CSV exports neutralize formula injection (`OWASP CWE-1236`).
- See [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

---

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

Released under the [MIT License](LICENSE).
