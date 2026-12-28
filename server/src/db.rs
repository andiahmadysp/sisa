use std::path::Path;
use std::str::FromStr;

use sisa_core::categories::default_categories;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::auth::{hash_password_async, now_utc_str};

pub async fn connect_and_migrate(database_url: &str) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .pragma("temp_store", "memory")
        .pragma("cache_size", "-64000")
        .pragma("mmap_size", "134217728")
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub async fn next_server_seq(tx: &mut Transaction<'_, Sqlite>) -> Result<i64, sqlx::Error> {
    let seq: i64 =
        sqlx::query_scalar("UPDATE sync_seq SET value = value + 1 WHERE id = 1 RETURNING value")
            .fetch_one(&mut **tx)
            .await?;
    Ok(seq)
}

pub async fn current_server_seq(tx: &mut Transaction<'_, Sqlite>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM sync_seq WHERE id = 1")
        .fetch_one(&mut **tx)
        .await
}

pub async fn create_user(
    pool: &SqlitePool,
    user_id: &str,
    username: &str,
    password: &str,
) -> Result<(), String> {
    let clean_id = user_id.trim();
    let clean_name = username.trim();
    if clean_id.is_empty() || clean_name.is_empty() {
        return Err("Username cannot be empty".to_string());
    }
    if password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }
    let hash = hash_password_async(password.to_string()).await?;
    let now = now_utc_str();
    let key = clean_name.to_lowercase();
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM users WHERE LOWER(username) = ?1")
            .bind(&key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    if existing.is_some() {
        return Err(format!("Username already exists: {clean_name}"));
    }
    let seq = next_server_seq(&mut tx).await.map_err(|e| e.to_string())?;

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, monthly_budget, period_start_day, buffer_percent, created_at, updated_at, server_seq)
         VALUES (?1, ?2, ?3, NULL, 1, 10, ?4, ?4, ?5)",
    )
    .bind(clean_id)
    .bind(clean_name)
    .bind(hash)
    .bind(&now)
    .bind(seq)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    for cat in default_categories() {
        sqlx::query(
            "INSERT OR IGNORE INTO categories (id, user_id, parent_id, name, sort_order, is_hidden)
             VALUES (?1, ?2, NULL, ?3, ?4, 0)",
        )
        .bind(cat.id)
        .bind(clean_id)
        .bind(cat.name)
        .bind(cat.sort_order)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn reset_password(
    pool: &SqlitePool,
    username: &str,
    new_password: &str,
) -> Result<(), String> {
    if username.trim().is_empty() {
        return Err("Username cannot be empty".to_string());
    }
    if new_password.is_empty() {
        return Err("Password cannot be empty".to_string());
    }
    let hash = hash_password_async(new_password.to_string()).await?;
    let now = now_utc_str();
    let key = username.trim().to_lowercase();
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let res = sqlx::query(
        "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE LOWER(username) = ?3",
    )
    .bind(hash)
    .bind(&now)
    .bind(&key)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if res.rows_affected() == 0 {
        return Err(format!("User not found: {username}"));
    }
    // Clear lockout and invalidate old sessions on password reset.
    sqlx::query("DELETE FROM login_attempts WHERE username_key = ?1")
        .bind(&key)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query(
        "DELETE FROM sessions WHERE user_id IN (SELECT id FROM users WHERE LOWER(username) = ?1)",
    )
    .bind(&key)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub entries: i64,
    pub total_amount: i64,
    pub bank_transactions: i64,
    pub category_rules: i64,
    pub excluded_entries: i64,
}

/// Import a history SQL dump atomically inside ONE transaction (PRD Section 11 & F12).
/// Normalizes timestamps to canonical `.000Z` UTC and assigns `server_seq` for first sync.
pub async fn import_history_sql(
    pool: &SqlitePool,
    sql_path: &Path,
) -> Result<ImportSummary, String> {
    let sql = std::fs::read_to_string(sql_path).map_err(|e| format!("read sql: {e}"))?;
    let sanitized = strip_outer_tx_statements(&sql);

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sanitized))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("exec history sql: {e}"))?;

    let seq = next_server_seq(&mut tx).await.map_err(|e| e.to_string())?;
    let now = now_utc_str();
    // Normalize imported timestamps (bare SQLite, whole-second Z, or ±HH:MM offsets) to canonical `.000Z` UTC.
    let norm = |raw: &str| {
        sisa_core::budget::normalize_rfc3339_millis(raw).unwrap_or_else(|| {
            if !raw.contains('Z') && !raw.contains('+') && raw.len() == 19 {
                format!("{}.000Z", raw.replace(' ', "T"))
            } else {
                raw.to_string()
            }
        })
    };
    let entry_rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, created_at, updated_at FROM entries WHERE server_seq = 0")
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    for (id, created_at, updated_at) in entry_rows {
        sqlx::query(
            "UPDATE entries SET server_seq = ?1, created_at = ?2, updated_at = ?3 WHERE id = ?4",
        )
        .bind(seq)
        .bind(norm(&created_at))
        .bind(norm(&updated_at))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    let rule_rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT user_id, keyword, updated_at FROM category_rules WHERE server_seq = 0",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    for (uid, kw, updated_at) in rule_rows {
        sqlx::query(
            "UPDATE category_rules SET server_seq = ?1, updated_at = ?2 WHERE user_id = ?3 AND keyword = ?4",
        )
        .bind(seq)
        .bind(norm(&updated_at))
        .bind(uid)
        .bind(kw)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    for tbl in ["period_settings", "recurring_rules", "no_spend_days"] {
        let q = format!("UPDATE {tbl} SET server_seq = ?1 WHERE server_seq = 0");
        sqlx::query(sqlx::AssertSqlSafe(q))
            .bind(seq)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    sqlx::query("UPDATE users SET server_seq = ?1, updated_at = ?2 WHERE server_seq = 0")
        .bind(seq)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    let (entries, total_amount, excluded_entries): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0), COALESCE(SUM(CASE WHEN excluded_from_stats = 1 THEN 1 ELSE 0 END), 0) FROM entries",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let bank_transactions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bank_transactions")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let category_rules: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM category_rules")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;

    Ok(ImportSummary {
        entries,
        total_amount,
        bank_transactions,
        category_rules,
        excluded_entries,
    })
}

fn strip_outer_tx_statements(sql: &str) -> String {
    sql.lines()
        .filter(|line| {
            let no_comment = line.split("--").next().unwrap_or(line).trim();
            let upper = no_comment.to_uppercase();
            !matches!(
                upper.as_str(),
                "BEGIN;" | "BEGIN TRANSACTION;" | "COMMIT;" | "END;" | "END TRANSACTION;"
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
