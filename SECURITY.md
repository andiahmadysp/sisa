# Security Policy

## Reporting a Vulnerability

If you discover a security issue in Sisa, please do **not** open a public GitHub issue. Report it privately through **GitHub Security Advisories** ("Report a vulnerability" in the repository's **Security** tab), including:

- Affected component (`core/`, `server/`, `android/`, or `deploy/`)
- Steps to reproduce or proof of concept
- Potential impact

You can expect an initial response as soon as possible.

## Security Design Notes

- **HTTPS-only in release builds:** Plain HTTP cleartext config lives exclusively in `android/app/src/debug/`.
- **Authentication:** Passwords hashed with Argon2id; login rate-limiting and lockout are fail-closed; session tokens are stored hashed with sliding expiry.
- **Local storage:** Auth tokens on Android are encrypted with Tink AES-256-GCM + Jetpack DataStore.
- **Exports:** CSV export neutralizes spreadsheet formula injection (OWASP CWE-1236).
- **Private data:** `docs/expense_history.sql`, databases, `.env`, and signing keystores are git-ignored and must never be committed.
