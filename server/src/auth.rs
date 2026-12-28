use argon2::password_hash::PasswordHasher;
use argon2::password_hash::phc::PasswordHash;
use argon2::{Algorithm, Argon2, Params, PasswordVerifier, Version};
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};

pub use sisa_core::budget::now_rfc3339 as now_utc_str;

pub const SESSION_TTL_DAYS: i64 = 90;
pub const SESSION_REFRESH_INTERVAL_SECS: i64 = 3600;
pub const MAX_FAILED_LOGINS: i64 = 5;
pub const LOCKOUT_MINUTES: i64 = 15;
pub const MAX_PASSWORD_BYTES: usize = 1024;
pub const MAX_USERNAME_BYTES: usize = 128;
pub const MAX_ARGON2_CONCURRENCY: usize = 4;

fn argon2_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(MAX_ARGON2_CONCURRENCY))
}

// PRD Section 12.1: Argon2id with at least 19 MiB (19456 KiB), 2 iterations, parallelism 1.
fn hasher() -> Argon2<'static> {
    let params = Params::new(19_456, 2, 1, None).expect("valid argon2 params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn hash_password(password: &str) -> Result<String, String> {
    if password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err("Password too long".to_string());
    }
    let hash = hasher()
        .hash_password(password.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, encoded_hash: &str) -> bool {
    if password.len() > MAX_PASSWORD_BYTES || encoded_hash.is_empty() || encoded_hash == "!" {
        return false;
    }
    let Ok(parsed) = PasswordHash::new(encoded_hash) else {
        return false;
    };
    hasher()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub async fn hash_password_async(password: String) -> Result<String, String> {
    let _permit = argon2_semaphore()
        .acquire()
        .await
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| e.to_string())?
}

/// Bounded Argon2id verification (`None` when all concurrency permits are busy -> caller returns 503).
pub async fn verify_password_bounded(password: String, encoded_hash: String) -> Option<bool> {
    let _permit = argon2_semaphore().try_acquire().ok()?;
    Some(
        tokio::task::spawn_blocking(move || verify_password(&password, &encoded_hash))
            .await
            .unwrap_or(false),
    )
}

/// Generate a random 256-bit (32-byte) hex-encoded session token (PRD Section 12.2).
pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn expiry_utc_str() -> String {
    (Utc::now() + Duration::days(SESSION_TTL_DAYS))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn lockout_until_str() -> String {
    (Utc::now() + Duration::minutes(LOCKOUT_MINUTES))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn stale_attempt_cutoff_str() -> String {
    (Utc::now() - Duration::hours(24)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn is_timestamp_expired(ts: &str) -> bool {
    let Ok(dt) = DateTime::parse_from_rfc3339(ts) else {
        return true;
    };
    dt.with_timezone(&Utc) <= Utc::now()
}

pub fn should_refresh_session(last_seen_at: &str) -> bool {
    let Ok(dt) = DateTime::parse_from_rfc3339(last_seen_at) else {
        return true;
    };
    (Utc::now() - dt.with_timezone(&Utc)).num_seconds() >= SESSION_REFRESH_INTERVAL_SECS
}
