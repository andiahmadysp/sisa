use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sisa_core::budget::normalize_rfc3339_millis;
use sisa_core::categories::is_valid_category;
use sisa_core::export::{CsvEntryRow, write_entries_csv};
use sisa_core::models::{
    AuthSession, CategoryRule, Entry, NoSpendDay, PeriodSetting, RecurringRule, ReleaseInfo,
    SyncPayload, SyncResponse, UserSettings,
};
use sqlx::{Row, SqlitePool};
use tokio::sync::OnceCell;
use tower_http::trace::TraceLayer;

use crate::auth::{
    MAX_FAILED_LOGINS, MAX_PASSWORD_BYTES, MAX_USERNAME_BYTES, expiry_utc_str,
    generate_session_token, hash_password_async, hash_token, is_timestamp_expired,
    lockout_until_str, now_utc_str, should_refresh_session, stale_attempt_cutoff_str,
    verify_password_bounded,
};
use crate::db::{current_server_seq, next_server_seq};

const MAX_SYNC_ITEMS: usize = 5_000;
const MAX_MONEY_AMOUNT: i64 = 10_000_000_000_000;
const MAX_NAME_CHARS: usize = 200;
const MAX_KEYWORD_CHARS: usize = 100;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub release_info: Arc<ReleaseInfo>,
}

impl AppState {
    pub fn new(pool: SqlitePool) -> Self {
        let download_url = std::env::var("SISA_LATEST_APK_URL")
            .ok()
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_default();
        Self {
            pool,
            release_info: Arc::new(ReleaseInfo {
                version: std::env::var("SISA_LATEST_VERSION")
                    .unwrap_or_else(|_| "0.1.0".to_string()),
                version_code: std::env::var("SISA_LATEST_VERSION_CODE")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1),
                download_url,
                notes: std::env::var("SISA_LATEST_NOTES")
                    .unwrap_or_else(|_| "Initial release".to_string()),
            }),
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    let login_route = post(login).layer(DefaultBodyLimit::max(4 * 1024));
    let sync_route = post(sync).layer(DefaultBodyLimit::max(4 * 1024 * 1024));
    Router::new()
        .route("/health", get(health))
        .route("/releases/latest", get(latest_release))
        .route("/auth/login", login_route)
        .route("/auth/logout", post(logout))
        .route("/sync", sync_route)
        .route("/export.csv", get(export_csv))
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn security_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
    );
    if path.starts_with("/auth/") || path == "/sync" || path == "/export.csv" {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    resp
}

fn is_valid_iso_date(s: &str) -> bool {
    s.len() == 10 && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

fn normalize_sync_ts(raw: &str, max_ts: &str) -> Option<String> {
    let norm = normalize_rfc3339_millis(raw)?;
    if norm.as_str() < "2000-01-01T00:00:00.000Z" || norm.as_str() > max_ts {
        return None;
    }
    Some(norm)
}

fn normalize_optional_deleted_at(raw: Option<String>) -> Result<Option<String>, ()> {
    match raw {
        None => Ok(None),
        Some(s) => normalize_rfc3339_millis(&s).map(Some).ok_or(()),
    }
}

fn within_char_limit(s: &str, max: usize) -> bool {
    s.chars().count() <= max
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

fn json_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorBody {
            error: message.into(),
        }),
    )
        .into_response()
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    raw.strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

async fn dummy_password_hash() -> Option<&'static str> {
    static DUMMY_HASH: OnceCell<String> = OnceCell::const_new();
    DUMMY_HASH
        .get_or_try_init(|| async {
            hash_password_async("sisa-dummy-password-for-timing".to_string()).await
        })
        .await
        .ok()
        .map(String::as_str)
}

fn safe_db_error_tag(err: &sqlx::Error) -> String {
    match err {
        sqlx::Error::Database(db_err) => db_err
            .code()
            .map(|c| format!("db:{c}"))
            .unwrap_or_else(|| "db:unknown".to_string()),
        sqlx::Error::PoolTimedOut => "pool_timeout".to_string(),
        sqlx::Error::RowNotFound => "row_not_found".to_string(),
        _ => "sqlx_error".to_string(),
    }
}

async fn authenticate(pool: &SqlitePool, headers: &HeaderMap) -> Result<String, Response> {
    let Some(token) = extract_bearer(headers) else {
        return Err(json_error(StatusCode::UNAUTHORIZED, "Missing bearer token"));
    };
    let token_hash = hash_token(token);
    let row =
        sqlx::query("SELECT user_id, expires_at, last_seen_at FROM sessions WHERE token_hash = ?1")
            .bind(&token_hash)
            .fetch_optional(pool)
            .await
            .map_err(|_| json_error(StatusCode::INTERNAL_SERVER_ERROR, "Database error"))?;

    let Some(row) = row else {
        return Err(json_error(StatusCode::UNAUTHORIZED, "Invalid session"));
    };
    let user_id: String = row.get("user_id");
    let expires_at: String = row.get("expires_at");
    let last_seen_at: String = row.get("last_seen_at");
    if is_timestamp_expired(&expires_at) {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?1")
            .bind(&token_hash)
            .execute(pool)
            .await;
        return Err(json_error(StatusCode::UNAUTHORIZED, "Session expired"));
    }

    // PRD 12.2: extend sliding session TTL, throttled to once per hour so reads don't contend on WAL writer lock.
    if should_refresh_session(&last_seen_at) {
        let now = now_utc_str();
        let next_exp = expiry_utc_str();
        let _ = sqlx::query(
            "UPDATE sessions SET expires_at = ?1, last_seen_at = ?2 WHERE token_hash = ?3",
        )
        .bind(next_exp)
        .bind(now)
        .bind(&token_hash)
        .execute(pool)
        .await;
    }

    Ok(user_id)
}

async fn health(State(state): State<AppState>) -> Response {
    let ok: Result<i64, _> = sqlx::query_scalar("SELECT 1").fetch_one(&state.pool).await;
    match ok {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "status": "ok",
                "version": env!("CARGO_PKG_VERSION")
            })),
        )
            .into_response(),
        Err(_) => json_error(StatusCode::SERVICE_UNAVAILABLE, "Database unavailable"),
    }
}

async fn latest_release(State(state): State<AppState>) -> Json<ReleaseInfo> {
    Json((*state.release_info).clone())
}

async fn login(State(state): State<AppState>, Json(req): Json<LoginRequest>) -> Response {
    let username = req.username.trim();
    if username.is_empty()
        || username.len() > MAX_USERNAME_BYTES
        || req.password.is_empty()
        || req.password.len() > MAX_PASSWORD_BYTES
    {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid username or password");
    }
    let key = username.to_lowercase();

    // Atomically check lockout and reserve an attempt slot before slow Argon2id hashing
    // to close the concurrent brute-force TOCTOU race. Fail closed on DB errors.
    match reserve_login_attempt(&state.pool, &key).await {
        Ok(true) => {}
        Ok(false) => {
            return json_error(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many failed attempts. Try again in 15 minutes.",
            );
        }
        Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Database error"),
    }

    // Match username case-insensitively to stay consistent with `login_attempts.username_key`.
    let user_row =
        sqlx::query("SELECT id, username, password_hash FROM users WHERE LOWER(username) = ?1")
            .bind(&key)
            .fetch_optional(&state.pool)
            .await;

    let Ok(user_opt) = user_row else {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Database error");
    };

    let (real_user, hash_to_verify) = match user_opt {
        Some(row) => {
            let hash: String = row.get("password_hash");
            if hash.is_empty() || hash == "!" {
                let Some(dummy) = dummy_password_hash().await else {
                    return json_error(StatusCode::SERVICE_UNAVAILABLE, "Busy, try again shortly");
                };
                (None, dummy.to_string())
            } else {
                (Some(row), hash)
            }
        }
        None => {
            let Some(dummy) = dummy_password_hash().await else {
                return json_error(StatusCode::SERVICE_UNAVAILABLE, "Busy, try again shortly");
            };
            (None, dummy.to_string())
        }
    };

    let Some(verified) = verify_password_bounded(req.password.clone(), hash_to_verify).await else {
        release_login_attempt(&state.pool, &key).await;
        return json_error(StatusCode::SERVICE_UNAVAILABLE, "Busy, try again shortly");
    };
    let valid = real_user.is_some() && verified;

    if !valid {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid username or password");
    }

    let now = now_utc_str();
    let _ = sqlx::query("DELETE FROM login_attempts WHERE username_key = ?1 OR updated_at < ?2")
        .bind(&key)
        .bind(stale_attempt_cutoff_str())
        .execute(&state.pool)
        .await;
    let _ = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?1")
        .bind(&now)
        .execute(&state.pool)
        .await;

    let user = real_user.unwrap();
    let user_id: String = user.get("id");
    let canonical_username: String = user.get("username");
    let raw_token = generate_session_token();
    let token_hash = hash_token(&raw_token);
    let expires_at = expiry_utc_str();

    if sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, last_seen_at) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&token_hash)
    .bind(&user_id)
    .bind(&expires_at)
    .bind(&now)
    .execute(&state.pool)
    .await
    .is_err()
    {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Could not create session");
    }

    (
        StatusCode::OK,
        Json(AuthSession {
            user_id,
            username: canonical_username,
            token: raw_token,
            expires_at,
        }),
    )
        .into_response()
}

/// Atomically check lockout and reserve an attempt slot before hashing; also prunes stale rows.
async fn reserve_login_attempt(pool: &SqlitePool, key: &str) -> Result<bool, sqlx::Error> {
    let now = now_utc_str();
    let lock_until = lockout_until_str();
    let stale_cutoff = stale_attempt_cutoff_str();
    let mut tx = pool.begin().await?;
    let _ = sqlx::query("DELETE FROM login_attempts WHERE updated_at < ?1")
        .bind(&stale_cutoff)
        .execute(&mut *tx)
        .await;
    let locked: Option<Option<String>> =
        sqlx::query_scalar("SELECT locked_until FROM login_attempts WHERE username_key = ?1")
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(Some(ts)) = locked
        && !is_timestamp_expired(&ts)
    {
        tx.commit().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO login_attempts (username_key, failed_count, locked_until, updated_at)
         VALUES (?1, 1, NULL, ?2)
         ON CONFLICT(username_key) DO UPDATE SET
           failed_count = CASE
             WHEN login_attempts.locked_until IS NOT NULL AND login_attempts.locked_until <= ?2 THEN 1
             ELSE login_attempts.failed_count + 1
           END,
           locked_until = CASE
             WHEN login_attempts.locked_until IS NOT NULL AND login_attempts.locked_until <= ?2 THEN NULL
             WHEN login_attempts.failed_count + 1 >= ?3 THEN ?4
             ELSE login_attempts.locked_until
           END,
           updated_at = ?2",
    )
    .bind(key)
    .bind(&now)
    .bind(MAX_FAILED_LOGINS)
    .bind(&lock_until)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

async fn release_login_attempt(pool: &SqlitePool, key: &str) {
    let _ = sqlx::query(
        "UPDATE login_attempts
         SET failed_count = MAX(0, failed_count - 1),
             locked_until = CASE WHEN failed_count - 1 < ?2 THEN NULL ELSE locked_until END
         WHERE username_key = ?1",
    )
    .bind(key)
    .bind(MAX_FAILED_LOGINS)
    .execute(pool)
    .await;
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = extract_bearer(&headers) {
        let token_hash = hash_token(token);
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?1")
            .bind(token_hash)
            .execute(&state.pool)
            .await;
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<SyncPayload>,
) -> Response {
    let user_id = match authenticate(&state.pool, &headers).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    if payload.period_settings.len() > MAX_SYNC_ITEMS
        || payload.category_rules.len() > MAX_SYNC_ITEMS
        || payload.entries.len() > MAX_SYNC_ITEMS
        || payload.recurring_rules.len() > MAX_SYNC_ITEMS
        || payload.no_spend_days.len() > MAX_SYNC_ITEMS
    {
        return json_error(StatusCode::PAYLOAD_TOO_LARGE, "Sync batch too large");
    }

    let result = apply_sync(&state.pool, &user_id, payload).await;
    match result {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => {
            tracing::warn!(error = %safe_db_error_tag(&err), "sync failed");
            json_error(StatusCode::INTERNAL_SERVER_ERROR, "Sync failed")
        }
    }
}

async fn apply_sync(
    pool: &SqlitePool,
    user_id: &str,
    payload: SyncPayload,
) -> Result<SyncResponse, sqlx::Error> {
    let max_ts = (Utc::now() + chrono::Duration::hours(24))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut tx = pool.begin().await?;
    let has_pushes = payload.settings.is_some()
        || !payload.period_settings.is_empty()
        || !payload.category_rules.is_empty()
        || !payload.entries.is_empty()
        || !payload.recurring_rules.is_empty()
        || !payload.no_spend_days.is_empty();

    // Allocate one server_seq per non-empty sync transaction (safe under SQLite single-writer tx).
    let seq = if has_pushes {
        next_server_seq(&mut tx).await?
    } else {
        current_server_seq(&mut tx).await?
    };

    // 1. Apply user settings (conditional LWW update in a single statement).
    if let Some(s) = payload.settings
        && s.monthly_budget
            .is_none_or(|b| (0..=MAX_MONEY_AMOUNT).contains(&b))
        && let Some(norm_ts) = normalize_sync_ts(&s.updated_at, &max_ts)
    {
        sqlx::query(
            "UPDATE users SET monthly_budget = ?1, period_start_day = ?2, buffer_percent = ?3,
             updated_at = ?4, server_seq = ?5
             WHERE id = ?6 AND ?4 > updated_at",
        )
        .bind(s.monthly_budget)
        .bind(s.period_start_day.clamp(1, 31))
        .bind(s.buffer_percent.clamp(0, 20))
        .bind(&norm_ts)
        .bind(seq)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }

    // 2. Apply period settings.
    for p in payload.period_settings {
        if !is_valid_iso_date(&p.period_start)
            || !p
                .monthly_budget
                .is_none_or(|b| (0..=MAX_MONEY_AMOUNT).contains(&b))
        {
            continue;
        }
        let Some(norm_ts) = normalize_sync_ts(&p.updated_at, &max_ts) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO period_settings (user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at, server_seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(user_id, period_start) DO UPDATE SET
               monthly_budget = excluded.monthly_budget,
               buffer_percent = excluded.buffer_percent,
               period_start_day = excluded.period_start_day,
               updated_at = excluded.updated_at,
               server_seq = excluded.server_seq
             WHERE excluded.updated_at > period_settings.updated_at",
        )
        .bind(user_id)
        .bind(&p.period_start)
        .bind(p.monthly_budget)
        .bind(p.buffer_percent.clamp(0, 20))
        .bind(p.period_start_day.clamp(1, 31))
        .bind(&norm_ts)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }

    // 3. Apply category rules (skip unknown categories so one bad row can't poison the sync batch).
    for r in payload.category_rules {
        if !is_valid_category(&r.category_id)
            || r.keyword.is_empty()
            || !within_char_limit(&r.keyword, MAX_KEYWORD_CHARS)
        {
            continue;
        }
        let Some(norm_ts) = normalize_sync_ts(&r.updated_at, &max_ts) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO category_rules (user_id, keyword, category_id, updated_at, server_seq)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(user_id, keyword) DO UPDATE SET
               category_id = excluded.category_id,
               updated_at = excluded.updated_at,
               server_seq = excluded.server_seq
             WHERE excluded.updated_at > category_rules.updated_at",
        )
        .bind(user_id)
        .bind(&r.keyword)
        .bind(&r.category_id)
        .bind(&norm_ts)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }

    // 4. Apply entries (strict ownership + LWW in a single conditional upsert).
    for e in payload.entries {
        if e.amount <= 0
            || e.amount > MAX_MONEY_AMOUNT
            || !is_valid_iso_date(&e.spent_on)
            || !within_char_limit(&e.name, MAX_NAME_CHARS)
        {
            continue;
        }
        let Some(norm_updated) = normalize_sync_ts(&e.updated_at, &max_ts) else {
            continue;
        };
        let Ok(norm_deleted) = normalize_optional_deleted_at(e.deleted_at) else {
            continue;
        };
        let norm_created =
            normalize_rfc3339_millis(&e.created_at).unwrap_or_else(|| norm_updated.clone());
        let valid_cat = e.category_id.filter(|c| is_valid_category(c));
        sqlx::query(
            "INSERT INTO entries (id, user_id, name, amount, category_id, spent_on, recurring_id,
                                  is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats, server_seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               amount = excluded.amount,
               category_id = excluded.category_id,
               spent_on = excluded.spent_on,
               recurring_id = excluded.recurring_id,
               is_estimate = excluded.is_estimate,
               source = excluded.source,
               updated_at = excluded.updated_at,
               deleted_at = excluded.deleted_at,
               excluded_from_stats = excluded.excluded_from_stats,
               server_seq = excluded.server_seq
             WHERE entries.user_id = excluded.user_id
               AND excluded.updated_at > entries.updated_at",
        )
        .bind(&e.id)
        .bind(user_id)
        .bind(&e.name)
        .bind(e.amount)
        .bind(&valid_cat)
        .bind(&e.spent_on)
        .bind(&e.recurring_id)
        .bind(i32::from(e.is_estimate))
        .bind(&e.source)
        .bind(&norm_created)
        .bind(&norm_updated)
        .bind(&norm_deleted)
        .bind(i32::from(e.excluded_from_stats))
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }

    // 5. Apply recurring rules.
    for r in payload.recurring_rules {
        if r.amount <= 0
            || r.amount > MAX_MONEY_AMOUNT
            || !is_valid_iso_date(&r.effective_from)
            || !r.effective_until.as_deref().is_none_or(is_valid_iso_date)
            || !within_char_limit(&r.name, MAX_NAME_CHARS)
        {
            continue;
        }
        let Some(norm_updated) = normalize_sync_ts(&r.updated_at, &max_ts) else {
            continue;
        };
        let Ok(norm_deleted) = normalize_optional_deleted_at(r.deleted_at) else {
            continue;
        };
        let valid_cat = r.category_id.filter(|c| is_valid_category(c));
        sqlx::query(
            "INSERT INTO recurring_rules (id, user_id, name, amount, day_of_month, category_id,
                                          is_active, effective_from, effective_until, updated_at, deleted_at, server_seq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               amount = excluded.amount,
               day_of_month = excluded.day_of_month,
               category_id = excluded.category_id,
               is_active = excluded.is_active,
               effective_from = excluded.effective_from,
               effective_until = excluded.effective_until,
               updated_at = excluded.updated_at,
               deleted_at = excluded.deleted_at,
               server_seq = excluded.server_seq
             WHERE recurring_rules.user_id = excluded.user_id
               AND excluded.updated_at > recurring_rules.updated_at",
        )
        .bind(&r.id)
        .bind(user_id)
        .bind(&r.name)
        .bind(r.amount)
        .bind(r.day_of_month.clamp(1, 31))
        .bind(&valid_cat)
        .bind(i32::from(r.is_active))
        .bind(&r.effective_from)
        .bind(&r.effective_until)
        .bind(&norm_updated)
        .bind(&norm_deleted)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }

    // 6. Apply no-spend days.
    for d in payload.no_spend_days {
        if !is_valid_iso_date(&d.day) {
            continue;
        }
        let Some(norm_updated) = normalize_sync_ts(&d.updated_at, &max_ts) else {
            continue;
        };
        let Ok(norm_deleted) = normalize_optional_deleted_at(d.deleted_at) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO no_spend_days (user_id, day, updated_at, deleted_at, server_seq)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(user_id, day) DO UPDATE SET
               updated_at = excluded.updated_at,
               deleted_at = excluded.deleted_at,
               server_seq = excluded.server_seq
             WHERE excluded.updated_at > no_spend_days.updated_at",
        )
        .bind(user_id)
        .bind(&d.day)
        .bind(&norm_updated)
        .bind(&norm_deleted)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }

    // 7. Pull all rows newer than `since_seq` scoped strictly to `user_id`.
    let since = payload.since_seq.max(0);
    let latest_seq = current_server_seq(&mut tx).await?;

    let settings = sqlx::query(
        "SELECT id, username, monthly_budget, period_start_day, buffer_percent, updated_at
         FROM users WHERE id = ?1 AND server_seq > ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_optional(&mut *tx)
    .await?
    .map(row_to_settings);

    let period_settings = sqlx::query(
        "SELECT user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at
         FROM period_settings WHERE user_id = ?1 AND server_seq > ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(row_to_period_setting)
    .collect();

    let category_rules = sqlx::query(
        "SELECT user_id, keyword, category_id, updated_at
         FROM category_rules WHERE user_id = ?1 AND server_seq > ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(row_to_category_rule)
    .collect();

    let entries = sqlx::query(
        "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
         FROM entries WHERE user_id = ?1 AND server_seq > ?2 ORDER BY server_seq ASC",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(row_to_entry)
    .collect();

    let recurring_rules = sqlx::query(
        "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
         FROM recurring_rules WHERE user_id = ?1 AND server_seq > ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(row_to_recurring)
    .collect();

    let no_spend_days = sqlx::query(
        "SELECT user_id, day, updated_at, deleted_at
         FROM no_spend_days WHERE user_id = ?1 AND server_seq > ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(row_to_no_spend)
    .collect();

    tx.commit().await?;

    Ok(SyncResponse {
        server_seq: latest_seq,
        settings,
        period_settings,
        category_rules,
        entries,
        recurring_rules,
        no_spend_days,
    })
}

fn row_to_settings(r: sqlx::sqlite::SqliteRow) -> UserSettings {
    UserSettings {
        user_id: r.get("id"),
        username: r.get("username"),
        monthly_budget: r.get("monthly_budget"),
        period_start_day: r.get("period_start_day"),
        buffer_percent: r.get("buffer_percent"),
        updated_at: r.get("updated_at"),
    }
}

fn row_to_period_setting(r: sqlx::sqlite::SqliteRow) -> PeriodSetting {
    PeriodSetting {
        user_id: r.get("user_id"),
        period_start: r.get("period_start"),
        monthly_budget: r.get("monthly_budget"),
        buffer_percent: r.get("buffer_percent"),
        period_start_day: r.get("period_start_day"),
        updated_at: r.get("updated_at"),
    }
}

fn row_to_category_rule(r: sqlx::sqlite::SqliteRow) -> CategoryRule {
    CategoryRule {
        user_id: r.get("user_id"),
        keyword: r.get("keyword"),
        category_id: r.get("category_id"),
        updated_at: r.get("updated_at"),
    }
}

fn row_to_entry(r: sqlx::sqlite::SqliteRow) -> Entry {
    Entry {
        id: r.get("id"),
        user_id: r.get("user_id"),
        name: r.get("name"),
        amount: r.get("amount"),
        category_id: r.get("category_id"),
        spent_on: r.get("spent_on"),
        recurring_id: r.get("recurring_id"),
        is_estimate: r.get::<i32, _>("is_estimate") != 0,
        source: r.get("source"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
        deleted_at: r.get("deleted_at"),
        excluded_from_stats: r.get::<i32, _>("excluded_from_stats") != 0,
    }
}

fn row_to_recurring(r: sqlx::sqlite::SqliteRow) -> RecurringRule {
    RecurringRule {
        id: r.get("id"),
        user_id: r.get("user_id"),
        name: r.get("name"),
        amount: r.get("amount"),
        day_of_month: r.get("day_of_month"),
        category_id: r.get("category_id"),
        is_active: r.get::<i32, _>("is_active") != 0,
        effective_from: r.get("effective_from"),
        effective_until: r.get("effective_until"),
        updated_at: r.get("updated_at"),
        deleted_at: r.get("deleted_at"),
    }
}

fn row_to_no_spend(r: sqlx::sqlite::SqliteRow) -> NoSpendDay {
    NoSpendDay {
        user_id: r.get("user_id"),
        day: r.get("day"),
        updated_at: r.get("updated_at"),
        deleted_at: r.get("deleted_at"),
    }
}

async fn export_csv(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user_id = match authenticate(&state.pool, &headers).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    let rows = match sqlx::query(
        "SELECT id, spent_on, name, amount, category_id, source, is_estimate, excluded_from_stats
         FROM entries WHERE user_id = ?1 AND deleted_at IS NULL
         ORDER BY spent_on DESC, created_at DESC",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Export failed"),
    };

    struct ExportRow {
        id: String,
        spent_on: String,
        name: String,
        amount: i64,
        category_id: String,
        source: String,
        is_estimate: bool,
        excluded_from_stats: bool,
    }

    let parsed: Vec<ExportRow> = rows
        .into_iter()
        .map(|r| ExportRow {
            id: r.get("id"),
            spent_on: r.get("spent_on"),
            name: r.get("name"),
            amount: r.get("amount"),
            category_id: r
                .get::<Option<String>, _>("category_id")
                .unwrap_or_default(),
            source: r.get("source"),
            is_estimate: r.get::<i32, _>("is_estimate") != 0,
            excluded_from_stats: r.get::<i32, _>("excluded_from_stats") != 0,
        })
        .collect();

    let body = write_entries_csv(parsed.iter().map(|r| CsvEntryRow {
        id: &r.id,
        spent_on: &r.spent_on,
        name: &r.name,
        amount: r.amount,
        category_id: &r.category_id,
        source: &r.source,
        is_estimate: r.is_estimate,
        excluded_from_stats: r.excluded_from_stats,
    }));

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sisa-export.csv\"",
            ),
        ],
        body,
    )
        .into_response()
}
