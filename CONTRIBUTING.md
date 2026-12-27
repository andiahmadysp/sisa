# Contributing to Sisa

Thank you for helping improve Sisa!

## Development Workflow

1. Fork the repository and create a branch for your change.
2. Keep changes focused and small, matching existing conventions in Rust (`core/`, `server/`) and Kotlin/Compose (`android/`).
3. Run the relevant checks before opening a pull request:
   - **Rust:**
     ```bash
     cargo fmt --all -- --check
     cargo clippy --all-targets -- -D warnings
     cargo test
     ```
   - **Android** (after rebuilding Rust bindings if `core/` changed):
     ```bash
     bash android/build-rust.sh
     ./android/gradlew -p android assembleDebug testDebugUnitTest
     ```
4. Never commit real financial data, SQLite databases (`*.db`, `*.sqlite*`), CSV exports, keystores (`*.jks`, `*.keystore`), or `.env` files.
5. Open a pull request describing what changed, why, and how you tested it.

## Bug Reports & Feature Ideas

Please open a GitHub issue with:
- Device model & Android version (for app issues)
- Steps to reproduce and expected vs. actual behavior
- Screenshots or logs (with any personal amounts/names removed)
