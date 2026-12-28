use std::collections::HashMap;
use std::path::Path;

use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::budget::{
    build_category_breakdown, build_week_bars, compute_budget, compute_gap_estimate,
    counts_in_report, find_gap_days, fixed_bills_total, is_newer_ts, is_valid_iso_date,
    now_rfc3339, period_bounds, recurring_charge_date, recurring_entry_id, report_total,
};
use crate::categories::{
    UNCATEGORIZED, UserRuleMatcher, categorize_with_matcher, default_categories, is_valid_category,
    normalize_text,
};
use crate::export::{CsvEntryRow, write_entries_csv};
use crate::models::{
    CategoryInfo, CategoryRule, Entry, HistoryDayGroup, HistoryNameGroup, HistorySnapshot,
    HomeSnapshot, InputEvent, InputMetricsSummary, InputPreview, MonthSnapshot, NoSpendDay,
    PeriodSetting, RecurringRule, RepeatChip, SyncPayload, SyncResponse, UserSettings,
};
use crate::money::{SisaError, format_short_plain};
use crate::parser::{evaluate_voice_candidates_with_matcher, parse_input_with_matcher};

pub struct Store {
    conn: Connection,
    user_matcher: Option<UserRuleMatcher>,
    last_materialized_key: Option<String>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, SisaError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| SisaError::Storage(format!("create db dir: {e}")))?;
        }
        let conn = Connection::open(path).map_err(map_db)?;
        let store = Self {
            conn,
            user_matcher: None,
            last_materialized_key: None,
        };
        store.init()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, SisaError> {
        let conn = Connection::open_in_memory().map_err(map_db)?;
        let store = Self {
            conn,
            user_matcher: None,
            last_materialized_key: None,
        };
        store.init()?;
        Ok(store)
    }

    fn init(&self) -> Result<(), SisaError> {
        self.conn
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA cache_size = -8000;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;",
            )
            .map_err(map_db)?;

        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(map_db)?;

        if version < 1 {
            self.conn
                .execute_batch(
                    "BEGIN;
                     CREATE TABLE IF NOT EXISTS sync_meta (
                       key TEXT PRIMARY KEY,
                       value TEXT NOT NULL
                     );
                     CREATE TABLE IF NOT EXISTS users (
                       id TEXT PRIMARY KEY,
                       username TEXT NOT NULL UNIQUE,
                       monthly_budget INTEGER,
                       period_start_day INTEGER NOT NULL DEFAULT 1,
                       buffer_percent INTEGER NOT NULL DEFAULT 10,
                       updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                       dirty INTEGER NOT NULL DEFAULT 0
                     );
                     CREATE TABLE IF NOT EXISTS period_settings (
                       user_id TEXT NOT NULL,
                       period_start TEXT NOT NULL,
                       monthly_budget INTEGER,
                       buffer_percent INTEGER NOT NULL DEFAULT 10,
                       period_start_day INTEGER NOT NULL DEFAULT 1,
                       updated_at TEXT NOT NULL,
                       dirty INTEGER NOT NULL DEFAULT 0,
                       PRIMARY KEY (user_id, period_start)
                     );
                     CREATE TABLE IF NOT EXISTS categories (
                       id TEXT PRIMARY KEY,
                       user_id TEXT NOT NULL,
                       parent_id TEXT,
                       name TEXT NOT NULL,
                       sort_order INTEGER NOT NULL,
                       is_hidden INTEGER NOT NULL DEFAULT 0
                     );
                     CREATE TABLE IF NOT EXISTS category_rules (
                       user_id TEXT NOT NULL,
                       keyword TEXT NOT NULL,
                       category_id TEXT NOT NULL,
                       updated_at TEXT NOT NULL,
                       dirty INTEGER NOT NULL DEFAULT 0,
                       PRIMARY KEY (user_id, keyword)
                     );
                     CREATE TABLE IF NOT EXISTS entries (
                       id TEXT PRIMARY KEY,
                       user_id TEXT NOT NULL,
                       name TEXT NOT NULL,
                       amount INTEGER NOT NULL CHECK (amount > 0),
                       category_id TEXT,
                       spent_on TEXT NOT NULL,
                       recurring_id TEXT,
                       is_estimate INTEGER NOT NULL DEFAULT 0,
                       source TEXT NOT NULL,
                       created_at TEXT NOT NULL,
                       updated_at TEXT NOT NULL,
                       deleted_at TEXT,
                       excluded_from_stats INTEGER NOT NULL DEFAULT 0,
                       dirty INTEGER NOT NULL DEFAULT 0
                     );
                     CREATE INDEX IF NOT EXISTS idx_entries_user_date ON entries(user_id, spent_on);
                     CREATE INDEX IF NOT EXISTS idx_entries_dirty ON entries(dirty);
                     CREATE TABLE IF NOT EXISTS recurring_rules (
                       id TEXT PRIMARY KEY,
                       user_id TEXT NOT NULL,
                       name TEXT NOT NULL,
                       amount INTEGER NOT NULL CHECK (amount > 0),
                       day_of_month INTEGER NOT NULL,
                       category_id TEXT,
                       is_active INTEGER NOT NULL DEFAULT 1,
                       effective_from TEXT NOT NULL,
                       effective_until TEXT,
                       updated_at TEXT NOT NULL,
                       deleted_at TEXT,
                       dirty INTEGER NOT NULL DEFAULT 0
                     );
                     CREATE TABLE IF NOT EXISTS no_spend_days (
                       user_id TEXT NOT NULL,
                       day TEXT NOT NULL,
                       updated_at TEXT NOT NULL,
                       deleted_at TEXT,
                       dirty INTEGER NOT NULL DEFAULT 0,
                       PRIMARY KEY (user_id, day)
                     );
                     CREATE TABLE IF NOT EXISTS bank_transactions (
                       id TEXT PRIMARY KEY,
                       account TEXT NOT NULL,
                       occurred_on TEXT NOT NULL,
                       amount INTEGER NOT NULL,
                       name TEXT NOT NULL,
                       raw_name TEXT,
                       kind TEXT NOT NULL,
                       category_id TEXT
                     );
                     CREATE TABLE IF NOT EXISTS input_events (
                       id INTEGER PRIMARY KEY AUTOINCREMENT,
                       at TEXT NOT NULL,
                       source TEXT NOT NULL,
                       outcome TEXT NOT NULL,
                       duration_ms INTEGER NOT NULL
                     );
                     PRAGMA user_version = 1;
                     COMMIT;",
                )
                .map_err(map_db)?;
        }
        if version < 2 {
            // Replace full dirty index with compact partial index (near-zero size when synced).
            self.conn
                .execute_batch(
                    "BEGIN;
                     DROP INDEX IF EXISTS idx_entries_dirty;
                     CREATE INDEX IF NOT EXISTS idx_entries_dirty ON entries(user_id) WHERE dirty = 1;
                     PRAGMA user_version = 2;
                     COMMIT;",
                )
                .map_err(map_db)?;
        }
        Ok(())
    }

    fn invalidate_caches(&mut self) {
        self.user_matcher = None;
        self.last_materialized_key = None;
    }

    fn ensure_user_matcher(&mut self) -> Result<&UserRuleMatcher, SisaError> {
        if self.user_matcher.is_none() {
            let rules = self.list_category_rules()?;
            self.user_matcher = Some(UserRuleMatcher::from_rules(&rules));
        }
        Ok(self.user_matcher.as_ref().expect("matcher initialized"))
    }

    pub fn parse_input_cached(
        &mut self,
        text: &str,
        today: NaiveDate,
    ) -> Result<crate::models::ParseResult, SisaError> {
        let matcher = self.ensure_user_matcher()?;
        Ok(parse_input_with_matcher(text, today, matcher))
    }

    pub fn evaluate_voice_cached(
        &mut self,
        candidates: &[String],
        today: NaiveDate,
        ask_before_saving: bool,
    ) -> Result<crate::models::VoiceEvalResult, SisaError> {
        let matcher = self.ensure_user_matcher()?;
        Ok(evaluate_voice_candidates_with_matcher(
            candidates,
            today,
            matcher,
            ask_before_saving,
        ))
    }

    /// Strictly read-only live preview for typing: zero DB writes, period-scoped entry read, cached rules.
    pub fn preview_input_and_budget(
        &mut self,
        text: &str,
        today: NaiveDate,
    ) -> Result<InputPreview, SisaError> {
        let matcher = self.ensure_user_matcher()?;
        let parsed = parse_input_with_matcher(text, today, matcher);
        let today_str = today.format("%Y-%m-%d").to_string();
        let extra = if parsed.has_any_amount {
            parsed
                .items
                .iter()
                .filter(|item| {
                    item.spent_on == today_str && item.category_id.as_deref() != Some("transfer")
                })
                .fold(0i64, |acc, item| acc.saturating_add(item.amount))
        } else {
            0
        };
        let setting = self.get_effective_period_setting(today)?;
        let (ps, pe) = period_bounds(today, setting.period_start_day);
        let rules = self.list_all_recurring_rules_for_budget()?;
        let entries = self.list_active_entries_in_range(
            &ps.format("%Y-%m-%d").to_string(),
            &pe.format("%Y-%m-%d").to_string(),
        )?;
        let budget = compute_budget(today, &setting, &rules, &entries, extra);
        Ok(InputPreview { parsed, budget })
    }

    pub fn ensure_local_user(&mut self, user_id: &str, username: &str) -> Result<(), SisaError> {
        let now = now_rfc3339();
        self.conn
            .execute(
                "INSERT OR IGNORE INTO users (id, username, monthly_budget, period_start_day, buffer_percent, updated_at, dirty)
                 VALUES (?1, ?2, NULL, 1, 10, ?3, 0)",
                params![user_id, username, now],
            )
            .map_err(map_db)?;
        for cat in default_categories() {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO categories (id, user_id, parent_id, name, sort_order, is_hidden)
                     VALUES (?1, ?2, NULL, ?3, ?4, 0)",
                    params![cat.id, user_id, cat.name, cat.sort_order],
                )
                .map_err(map_db)?;
        }
        self.set_meta("active_user_id", user_id)?;
        self.invalidate_caches();
        Ok(())
    }

    pub fn active_user_id(&self) -> Result<String, SisaError> {
        if let Some(id) = self.get_meta("active_user_id")? {
            return Ok(id);
        }
        let found: Option<String> = self
            .conn
            .query_row("SELECT id FROM users ORDER BY rowid LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(map_db)?;
        match found {
            Some(id) => Ok(id),
            None => Err(SisaError::NotFound("No local user initialized".to_string())),
        }
    }

    pub fn clear_for_sign_out(&mut self) -> Result<(), SisaError> {
        self.conn
            .execute_batch(
                "DELETE FROM sync_meta;
                 DELETE FROM entries;
                 DELETE FROM category_rules;
                 DELETE FROM recurring_rules;
                 DELETE FROM no_spend_days;
                 DELETE FROM period_settings;
                 DELETE FROM users;
                 DELETE FROM categories;
                 DELETE FROM input_events;",
            )
            .map_err(map_db)?;
        self.invalidate_caches();
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, SisaError> {
        self.conn
            .query_row(
                "SELECT value FROM sync_meta WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_db)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), SisaError> {
        self.conn
            .execute(
                "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(map_db)?;
        Ok(())
    }

    pub fn categories(&self) -> Vec<CategoryInfo> {
        default_categories()
    }

    pub fn get_user_settings(&self) -> Result<UserSettings, SisaError> {
        let uid = self.active_user_id()?;
        self.conn
            .query_row(
                "SELECT id, username, monthly_budget, period_start_day, buffer_percent, updated_at
                 FROM users WHERE id = ?1",
                params![uid],
                |r| {
                    Ok(UserSettings {
                        user_id: r.get(0)?,
                        username: r.get(1)?,
                        monthly_budget: r.get(2)?,
                        period_start_day: r.get(3)?,
                        buffer_percent: r.get(4)?,
                        updated_at: r.get(5)?,
                    })
                },
            )
            .map_err(map_db)
    }

    pub fn update_settings(
        &mut self,
        monthly_budget: Option<i64>,
        buffer_percent: i32,
        period_start_day: i32,
        today: NaiveDate,
    ) -> Result<UserSettings, SisaError> {
        let uid = self.active_user_id()?;
        let now = now_rfc3339();
        let buffer = match buffer_percent {
            0 | 10 | 20 => buffer_percent,
            other => other.clamp(0, 20),
        };
        let start_day = period_start_day.clamp(1, 31);
        let budget = monthly_budget.filter(|v| *v > 0);

        // Snapshot previous period BEFORE mutating user defaults so past periods stay intact (fixes finding #4).
        let prev = self.get_user_settings()?;
        let (period_start, _) = period_bounds(today, start_day);
        let ps_str = period_start.format("%Y-%m-%d").to_string();
        let (prev_ps, _) = period_bounds(today, prev.period_start_day);
        let prev_month_end = prev_ps - chrono::Duration::days(1);
        let (older_ps, _) = period_bounds(prev_month_end, prev.period_start_day);
        if prev.monthly_budget.is_some() || prev.buffer_percent != 10 || prev.period_start_day != 1
        {
            self.ensure_period_snapshot_locked(
                &uid,
                &older_ps.format("%Y-%m-%d").to_string(),
                &prev,
            )?;
        }
        let prev_ps_str = prev_ps.format("%Y-%m-%d").to_string();
        if prev_ps_str != ps_str {
            self.ensure_period_snapshot_locked(&uid, &prev_ps_str, &prev)?;
        }

        self.conn
            .execute(
                "UPDATE users SET monthly_budget = ?1, buffer_percent = ?2, period_start_day = ?3,
                 updated_at = ?4, dirty = 1 WHERE id = ?5",
                params![budget, buffer, start_day, now, uid],
            )
            .map_err(map_db)?;

        self.conn
            .execute(
                "INSERT INTO period_settings (user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)
                 ON CONFLICT(user_id, period_start) DO UPDATE SET
                   monthly_budget = excluded.monthly_budget,
                   buffer_percent = excluded.buffer_percent,
                   period_start_day = excluded.period_start_day,
                   updated_at = excluded.updated_at,
                   dirty = 1",
                params![uid, ps_str, budget, buffer, start_day, now],
            )
            .map_err(map_db)?;

        self.last_materialized_key = None;
        self.get_user_settings()
    }

    fn ensure_period_snapshot_locked(
        &self,
        uid: &str,
        period_start: &str,
        fallback: &UserSettings,
    ) -> Result<(), SisaError> {
        let now = now_rfc3339();
        self.conn
            .execute(
                "INSERT OR IGNORE INTO period_settings (user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
                params![
                    uid,
                    period_start,
                    fallback.monthly_budget,
                    fallback.buffer_percent,
                    fallback.period_start_day,
                    now
                ],
            )
            .map_err(map_db)?;
        Ok(())
    }

    pub fn get_effective_period_setting(
        &self,
        date: NaiveDate,
    ) -> Result<PeriodSetting, SisaError> {
        let user = self.get_user_settings()?;
        let date_str = date.format("%Y-%m-%d").to_string();

        // Resolve the snapshot directly covering `date` so changing period_start_day doesn't shift history.
        let exact: Option<PeriodSetting> = self
            .conn
            .query_row(
                "SELECT user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at
                 FROM period_settings WHERE user_id = ?1 AND period_start <= ?2
                 ORDER BY period_start DESC LIMIT 1",
                params![user.user_id, date_str],
                |r| {
                    Ok(PeriodSetting {
                        user_id: r.get(0)?,
                        period_start: r.get(1)?,
                        monthly_budget: r.get(2)?,
                        buffer_percent: r.get(3)?,
                        period_start_day: r.get(4)?,
                        updated_at: r.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(map_db)?;

        Ok(exact.unwrap_or_else(|| {
            let (period_start, _) = period_bounds(date, user.period_start_day);
            PeriodSetting {
                user_id: user.user_id,
                period_start: period_start.format("%Y-%m-%d").to_string(),
                monthly_budget: user.monthly_budget,
                buffer_percent: user.buffer_percent,
                period_start_day: user.period_start_day,
                updated_at: user.updated_at,
            }
        }))
    }

    pub fn list_category_rules(&self) -> Result<Vec<CategoryRule>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT user_id, keyword, category_id, updated_at FROM category_rules WHERE user_id = ?1",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid], |r| {
                Ok(CategoryRule {
                    user_id: r.get(0)?,
                    keyword: r.get(1)?,
                    category_id: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    pub fn save_category_rule(
        &mut self,
        keyword: &str,
        category_id: &str,
    ) -> Result<(), SisaError> {
        let uid = self.active_user_id()?;
        let norm = normalize_text(keyword);
        if norm.is_empty() || !is_valid_category(category_id) {
            return Ok(());
        }
        let now = now_rfc3339();
        self.conn
            .execute(
                "INSERT INTO category_rules (user_id, keyword, category_id, updated_at, dirty)
                 VALUES (?1, ?2, ?3, ?4, 1)
                 ON CONFLICT(user_id, keyword) DO UPDATE SET
                   category_id = excluded.category_id,
                   updated_at = excluded.updated_at,
                   dirty = 1",
                params![uid, norm, category_id, now],
            )
            .map_err(map_db)?;
        self.user_matcher = None;
        Ok(())
    }

    pub fn add_entry(
        &mut self,
        name: &str,
        amount: i64,
        category_id: Option<String>,
        spent_on: &str,
        source: &str,
        is_estimate: bool,
    ) -> Result<Entry, SisaError> {
        if amount <= 0 {
            return Err(SisaError::InvalidInput(
                "Amount must be positive".to_string(),
            ));
        }
        if !is_valid_iso_date(spent_on) {
            return Err(SisaError::InvalidInput(
                "Date must be YYYY-MM-DD".to_string(),
            ));
        }
        let uid = self.active_user_id()?;
        let clean_name = if name.trim().is_empty() {
            "Expense".to_string()
        } else {
            name.trim().to_string()
        };
        let resolved_cat = match category_id {
            Some(ref c) if is_valid_category(c) => Some(c.clone()),
            Some(_) => None,
            None => {
                let matcher = self.ensure_user_matcher()?;
                categorize_with_matcher(&clean_name, matcher)
            }
        };
        let id = Uuid::new_v4().to_string();
        let now = now_rfc3339();
        let entry = Entry {
            id,
            user_id: uid,
            name: clean_name,
            amount,
            category_id: resolved_cat,
            spent_on: spent_on.to_string(),
            recurring_id: None,
            is_estimate,
            source: source.to_string(),
            created_at: now.clone(),
            updated_at: now,
            deleted_at: None,
            excluded_from_stats: false,
        };
        self.upsert_entry_row(&entry, true)?;
        Ok(entry)
    }

    pub fn get_entry(&self, id: &str) -> Result<Entry, SisaError> {
        let uid = self.active_user_id()?;
        self.conn
            .query_row(
                "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                        is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
                 FROM entries WHERE id = ?1 AND user_id = ?2",
                params![id, uid],
                row_to_entry,
            )
            .optional()
            .map_err(map_db)?
            .ok_or_else(|| SisaError::NotFound("Entry not found".to_string()))
    }

    pub fn update_entry(
        &mut self,
        id: &str,
        name: &str,
        amount: i64,
        category_id: Option<String>,
        spent_on: &str,
        learn_rule: bool,
    ) -> Result<Entry, SisaError> {
        if amount <= 0 {
            return Err(SisaError::InvalidInput(
                "Amount must be positive".to_string(),
            ));
        }
        if !is_valid_iso_date(spent_on) {
            return Err(SisaError::InvalidInput(
                "Date must be YYYY-MM-DD".to_string(),
            ));
        }
        let mut entry = self.get_entry(id)?;
        let clean_name = if name.trim().is_empty() {
            "Expense".to_string()
        } else {
            name.trim().to_string()
        };
        let valid_cat = category_id.filter(|c| is_valid_category(c));
        let cat_changed = valid_cat != entry.category_id;

        entry.name = clean_name;
        entry.amount = amount;
        entry.category_id = valid_cat.clone();
        entry.spent_on = spent_on.to_string();
        entry.is_estimate = false;
        entry.updated_at = now_rfc3339();
        self.upsert_entry_row(&entry, true)?;

        if learn_rule
            && cat_changed
            && entry.name != "Expense"
            && entry.name != "Estimate"
            && entry.name != "Estimated day"
            && let Some(cat) = valid_cat
        {
            self.save_category_rule(&entry.name, &cat)?;
        }
        Ok(entry)
    }

    pub fn set_entry_category(&mut self, id: &str, category_id: &str) -> Result<Entry, SisaError> {
        let entry = self.get_entry(id)?;
        self.update_entry(
            id,
            &entry.name,
            entry.amount,
            Some(category_id.to_string()),
            &entry.spent_on,
            true,
        )
    }

    pub fn delete_entry(&self, id: &str) -> Result<Entry, SisaError> {
        let mut entry = self.get_entry(id)?;
        let now = now_rfc3339();
        entry.deleted_at = Some(now.clone());
        entry.updated_at = now;
        self.upsert_entry_row(&entry, true)?;
        Ok(entry)
    }

    pub fn restore_entry(&self, id: &str) -> Result<Entry, SisaError> {
        let mut entry = self.get_entry(id)?;
        entry.deleted_at = None;
        entry.updated_at = now_rfc3339();
        self.upsert_entry_row(&entry, true)?;
        Ok(entry)
    }

    fn upsert_entry_row(&self, entry: &Entry, dirty: bool) -> Result<(), SisaError> {
        upsert_entry_row_on(&self.conn, entry, dirty)
    }

    pub fn list_active_entries_in_range(
        &self,
        start_iso: &str,
        end_iso: &str,
    ) -> Result<Vec<Entry>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                        is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
                 FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL AND spent_on >= ?2 AND spent_on <= ?3
                 ORDER BY spent_on DESC, created_at DESC",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid, start_iso, end_iso], row_to_entry)
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    pub fn list_active_entries(&self) -> Result<Vec<Entry>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                        is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
                 FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL
                 ORDER BY spent_on DESC, created_at DESC",
            )
            .map_err(map_db)?;
        let rows = stmt.query_map(params![uid], row_to_entry).map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    pub fn list_recurring_rules(&self) -> Result<Vec<RecurringRule>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                 FROM recurring_rules
                 WHERE user_id = ?1 AND deleted_at IS NULL AND effective_until IS NULL
                 ORDER BY day_of_month ASC, name ASC",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid], row_to_recurring)
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    fn list_all_recurring_rules_for_budget(&self) -> Result<Vec<RecurringRule>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                 FROM recurring_rules
                 WHERE user_id = ?1 AND deleted_at IS NULL
                 ORDER BY effective_from ASC, day_of_month ASC",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid], row_to_recurring)
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_recurring_rule(
        &mut self,
        id: Option<String>,
        name: &str,
        amount: i64,
        day_of_month: i32,
        category_id: Option<String>,
        is_active: bool,
        today: NaiveDate,
    ) -> Result<RecurringRule, SisaError> {
        if amount <= 0 {
            return Err(SisaError::InvalidInput(
                "Amount must be positive".to_string(),
            ));
        }
        let uid = self.active_user_id()?;
        let settings = self.get_user_settings()?;
        let (ps, _) = period_bounds(today, settings.period_start_day);
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let prev_end_str = (ps - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let now = now_rfc3339();

        let existing: Option<RecurringRule> = match id.as_deref() {
            Some(eid) => self
                .conn
                .query_row(
                    "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                     FROM recurring_rules WHERE id = ?1 AND user_id = ?2",
                    params![eid, uid],
                    row_to_recurring,
                )
                .optional()
                .map_err(map_db)?,
            None => None,
        };

        // If editing a rule that already applied to a previous period, close the old row at prev_end
        // and create a fresh rule starting this period so past months stay untouched (fixes finding #3).
        let rule_id = if let Some(mut old) = existing {
            if old.effective_from < ps_str {
                old.effective_until = Some(prev_end_str);
                old.updated_at = now.clone();
                self.upsert_recurring_row(&old, true)?;
                self.sync_current_period_recurring_entry(&uid, &old.id, ps, None, &now)?;
                Uuid::new_v4().to_string()
            } else {
                old.id
            }
        } else {
            id.unwrap_or_else(|| Uuid::new_v4().to_string())
        };

        let rule = RecurringRule {
            id: rule_id.clone(),
            user_id: uid.clone(),
            name: name.trim().to_string(),
            amount,
            day_of_month: day_of_month.clamp(1, 31),
            category_id: category_id.or_else(|| Some("bills".to_string())),
            is_active,
            effective_from: ps_str,
            effective_until: None,
            updated_at: now.clone(),
            deleted_at: None,
        };
        self.upsert_recurring_row(&rule, true)?;
        // Keep current period materialized entry aligned (or soft-deleted if paused).
        self.sync_current_period_recurring_entry(
            &uid,
            &rule.id,
            ps,
            if is_active { Some(&rule) } else { None },
            &now,
        )?;
        self.last_materialized_key = None;
        self.materialize_recurring_for_period(today)?;
        Ok(rule)
    }

    pub fn delete_recurring_rule(&mut self, id: &str, today: NaiveDate) -> Result<(), SisaError> {
        let uid = self.active_user_id()?;
        let settings = self.get_user_settings()?;
        let (ps, _) = period_bounds(today, settings.period_start_day);
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let prev_end_str = (ps - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let now = now_rfc3339();

        let existing: Option<RecurringRule> = self
            .conn
            .query_row(
                "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                 FROM recurring_rules WHERE id = ?1 AND user_id = ?2",
                params![id, uid],
                row_to_recurring,
            )
            .optional()
            .map_err(map_db)?;

        if let Some(mut rule) = existing {
            if rule.effective_from < ps_str {
                // Close from end of previous period so historical budgets stay unchanged.
                rule.effective_until = Some(prev_end_str);
            } else {
                rule.deleted_at = Some(now.clone());
                rule.is_active = false;
            }
            rule.updated_at = now.clone();
            self.upsert_recurring_row(&rule, true)?;
            self.sync_current_period_recurring_entry(&uid, &rule.id, ps, None, &now)?;
            self.last_materialized_key = None;
        }
        Ok(())
    }

    fn sync_current_period_recurring_entry(
        &self,
        uid: &str,
        rule_id: &str,
        period_start: NaiveDate,
        active_rule: Option<&RecurringRule>,
        now: &str,
    ) -> Result<(), SisaError> {
        let eid = recurring_entry_id(uid, rule_id, period_start);
        match active_rule {
            Some(r) => {
                let settings = self.get_user_settings()?;
                let (_, period_end) = period_bounds(period_start, settings.period_start_day);
                let charge_date = recurring_charge_date(period_start, period_end, r.day_of_month);
                self.conn
                    .execute(
                        "UPDATE entries SET name = ?1, amount = ?2, category_id = ?3, spent_on = ?4,
                         deleted_at = NULL, updated_at = ?5, dirty = 1
                         WHERE id = ?6 AND user_id = ?7",
                        params![
                            r.name,
                            r.amount,
                            r.category_id,
                            charge_date.format("%Y-%m-%d").to_string(),
                            now,
                            eid,
                            uid
                        ],
                    )
                    .map_err(map_db)?;
            }
            None => {
                self.conn
                    .execute(
                        "UPDATE entries SET deleted_at = ?1, updated_at = ?1, dirty = 1
                         WHERE id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
                        params![now, eid, uid],
                    )
                    .map_err(map_db)?;
            }
        }
        Ok(())
    }

    fn upsert_recurring_row(&self, rule: &RecurringRule, dirty: bool) -> Result<(), SisaError> {
        upsert_recurring_row_on(&self.conn, rule, dirty)
    }

    /// Generate deterministic recurring entries keyed on `(uid, rule_id, period_start)`
    /// so editing `day_of_month` never duplicates a bill in the same period.
    pub fn materialize_recurring_for_period(&mut self, today: NaiveDate) -> Result<i64, SisaError> {
        let uid = self.active_user_id()?;
        let setting = self.get_effective_period_setting(today)?;
        let (ps, pe) = period_bounds(today, setting.period_start_day);
        let cache_key = format!("{uid}:{ps}:{today}");
        if self.last_materialized_key.as_deref() == Some(cache_key.as_str()) {
            return Ok(0);
        }
        let rules = self.list_all_recurring_rules_for_budget()?;
        let mut inserted = 0i64;
        let now = now_rfc3339();
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let pe_str = pe.format("%Y-%m-%d").to_string();

        for rule in rules {
            if !rule.is_active
                || rule.deleted_at.is_some()
                || rule.effective_from > pe_str
                || rule
                    .effective_until
                    .as_deref()
                    .is_some_and(|e| e < ps_str.as_str())
            {
                continue;
            }
            let charge_date = recurring_charge_date(ps, pe, rule.day_of_month);
            if charge_date > today {
                continue;
            }
            let eid = recurring_entry_id(&uid, &rule.id, ps);
            let changed = self
                .conn
                .execute(
                    "INSERT OR IGNORE INTO entries (id, user_id, name, amount, category_id, spent_on, recurring_id,
                                                    is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats, dirty)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 'recurring', ?8, ?8, NULL, 0, 1)",
                    params![
                        eid,
                        uid,
                        rule.name,
                        rule.amount,
                        rule.category_id,
                        charge_date.format("%Y-%m-%d").to_string(),
                        rule.id,
                        now
                    ],
                )
                .map_err(map_db)?;
            inserted += changed as i64;
        }
        self.last_materialized_key = Some(cache_key);
        Ok(inserted)
    }

    pub fn list_no_spend_days(&self) -> Result<Vec<NoSpendDay>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT user_id, day, updated_at, deleted_at FROM no_spend_days WHERE user_id = ?1 AND deleted_at IS NULL",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid], |r| {
                Ok(NoSpendDay {
                    user_id: r.get(0)?,
                    day: r.get(1)?,
                    updated_at: r.get(2)?,
                    deleted_at: r.get(3)?,
                })
            })
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    pub fn mark_no_spend(&self, days: &[String]) -> Result<(), SisaError> {
        let uid = self.active_user_id()?;
        let now = now_rfc3339();
        for day in days {
            if !is_valid_iso_date(day) {
                return Err(SisaError::InvalidInput(
                    "Date must be YYYY-MM-DD".to_string(),
                ));
            }
            self.conn
                .execute(
                    "INSERT INTO no_spend_days (user_id, day, updated_at, deleted_at, dirty)
                     VALUES (?1, ?2, ?3, NULL, 1)
                     ON CONFLICT(user_id, day) DO UPDATE SET
                       updated_at = excluded.updated_at,
                       deleted_at = NULL,
                       dirty = 1",
                    params![uid, day, now],
                )
                .map_err(map_db)?;
        }
        Ok(())
    }

    pub fn estimate_gap_days(
        &mut self,
        days: &[String],
        today: NaiveDate,
    ) -> Result<i64, SisaError> {
        let setting = self.get_effective_period_setting(today)?;
        let entries = self.list_active_entries()?;
        let no_spend = self.list_no_spend_days()?;
        let estimate = compute_gap_estimate(today, setting.monthly_budget, &entries, &no_spend);
        if estimate <= 0 {
            self.mark_no_spend(days)?;
            return Ok(0);
        }
        for day in days {
            self.add_entry("Estimated day", estimate, None, day, "gap", true)?;
        }
        Ok(estimate)
    }

    pub fn repeat_chips_with_amounts(
        &self,
        today: NaiveDate,
    ) -> Result<Vec<RepeatChip>, SisaError> {
        let uid = self.active_user_id()?;
        let since = (today - chrono::Duration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT name, amount, category_id, source FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL AND excluded_from_stats = 0
                   AND spent_on >= ?2 AND source IN ('text', 'voice', 'repeat')
                   AND COALESCE(category_id, '') != 'transfer' AND is_estimate = 0
                 ORDER BY spent_on DESC, created_at DESC",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid, since], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(map_db)?;

        type ChipAgg = (String, i64, Option<String>, i32, i32);
        let mut counts: HashMap<(String, i64), ChipAgg> = HashMap::new();
        for row in rows.flatten() {
            let (name, amount, cat, src) = row;
            let key = (normalize_text(&name), amount);
            if key.0.is_empty() {
                continue;
            }
            let boost = if src == "import" { 0 } else { 1 };
            let entry = counts.entry(key).or_insert((name, amount, cat, 0, 0));
            entry.3 += 1;
            entry.4 += boost;
        }

        let mut ranked: Vec<_> = counts.into_values().collect();
        ranked.sort_by(|a, b| {
            b.3.cmp(&a.3)
                .then_with(|| b.4.cmp(&a.4))
                .then_with(|| a.0.cmp(&b.0))
        });
        ranked.truncate(3);

        Ok(ranked
            .into_iter()
            .map(|(name, amount, category_id, count, _)| {
                let first_word = name.split_whitespace().next().unwrap_or(&name);
                RepeatChip {
                    label: format!("{first_word} {}", format_short_plain(amount)),
                    name,
                    amount,
                    category_id,
                    count,
                }
            })
            .collect())
    }

    pub fn voice_biasing_strings(&self) -> Result<Vec<String>, SisaError> {
        let uid = self.active_user_id()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT name, COUNT(*) AS cnt FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL AND source != 'gap'
                 GROUP BY LOWER(name) ORDER BY cnt DESC LIMIT 25",
            )
            .map_err(map_db)?;
        let rows = stmt
            .query_map(params![uid], |r| r.get::<_, String>(0))
            .map_err(map_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_db)
    }

    pub fn record_input_event(&self, event: &InputEvent) -> Result<(), SisaError> {
        self.conn
            .execute(
                "INSERT INTO input_events (at, source, outcome, duration_ms) VALUES (?1, ?2, ?3, ?4)",
                params![event.at, event.source, event.outcome, event.duration_ms],
            )
            .map_err(map_db)?;
        Ok(())
    }

    pub fn input_metrics(&self) -> Result<InputMetricsSummary, SisaError> {
        let (total, voice_attempts, voice_saved, voice_undone, positive_count): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = self
            .conn
            .query_row(
                "SELECT
                   COUNT(*),
                   COALESCE(SUM(CASE WHEN source = 'voice' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN source = 'voice' AND outcome = 'saved' THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN source = 'voice' AND outcome IN ('undo', 'edit') THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(CASE WHEN duration_ms > 0 THEN 1 ELSE 0 END), 0)
                 FROM input_events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(map_db)?;
        let median: i64 = if positive_count == 0 {
            0
        } else {
            self.conn
                .query_row(
                    "SELECT duration_ms FROM input_events WHERE duration_ms > 0 ORDER BY duration_ms ASC LIMIT 1 OFFSET ?1",
                    params![positive_count / 2],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?
                .unwrap_or(0)
        };
        Ok(InputMetricsSummary {
            total_events: total,
            voice_attempts,
            voice_saved,
            voice_undone_or_edited: voice_undone,
            median_duration_ms: median,
        })
    }

    pub fn home_snapshot(
        &mut self,
        today: NaiveDate,
        preview_extra: i64,
    ) -> Result<HomeSnapshot, SisaError> {
        self.materialize_recurring_for_period(today)?;
        let setting = self.get_effective_period_setting(today)?;
        let (ps, pe) = period_bounds(today, setting.period_start_day);
        let rules = self.list_all_recurring_rules_for_budget()?;
        let earliest = ps.min(today - chrono::Duration::days(6));
        let latest = pe.max(today);
        let entries = self.list_active_entries_in_range(
            &earliest.format("%Y-%m-%d").to_string(),
            &latest.format("%Y-%m-%d").to_string(),
        )?;
        let no_spend = self.list_no_spend_days()?;

        let budget = compute_budget(today, &setting, &rules, &entries, preview_extra);
        let gap_days = find_gap_days(today, ps, &entries, &no_spend);
        let gap_estimate = if gap_days.is_empty() {
            0
        } else {
            compute_gap_estimate(today, setting.monthly_budget, &entries, &no_spend)
        };
        let (week_bars, chart_top, limit_ratio) =
            build_week_bars(today, &setting, &budget, &entries, &gap_days);
        let month_spent = report_total(&entries, &budget.period_start, &budget.today);
        let repeat_chips = self.repeat_chips_with_amounts(today)?;
        let pending_sync_count = self.pending_sync_count()?;
        let last_synced_at = self.get_meta("last_synced_at")?;
        let has_entries = if !entries.is_empty() {
            true
        } else {
            self.has_any_active_entry()?
        };

        Ok(HomeSnapshot {
            has_entries,
            budget,
            gap_days,
            gap_estimate,
            month_spent,
            week_bars,
            chart_top,
            limit_ratio,
            repeat_chips,
            pending_sync_count,
            last_synced_at,
        })
    }

    fn has_any_active_entry(&self) -> Result<bool, SisaError> {
        let uid = self.active_user_id()?;
        let found: Option<i32> = self
            .conn
            .query_row(
                "SELECT 1 FROM entries WHERE user_id = ?1 AND deleted_at IS NULL LIMIT 1",
                params![uid],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_db)?;
        Ok(found.is_some())
    }

    /// Report for the period containing `date`, counted up to `today`.
    pub fn month_snapshot(
        &self,
        today: NaiveDate,
        date: NaiveDate,
    ) -> Result<MonthSnapshot, SisaError> {
        let iso = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
        let date = date.min(today);
        let setting = self.get_effective_period_setting(date)?;
        let (ps, pe) = period_bounds(date, setting.period_start_day);
        let as_of = pe.min(today);
        let (from, to) = (iso(ps), iso(as_of));
        let rules = self.list_all_recurring_rules_for_budget()?;
        let entries = self.list_active_entries_in_range(&from, &to)?;

        let rules_to_come: Vec<RecurringRule> = rules
            .iter()
            .filter(|r| recurring_charge_date(ps, pe, r.day_of_month) > as_of)
            .cloned()
            .collect();

        // Compare the same number of days, so a month in progress is not set against a full one.
        let prev_date = ps - chrono::Duration::days(1);
        let prev_setting = self.get_effective_period_setting(prev_date)?;
        let (prev_ps, _) = period_bounds(prev_date, prev_setting.period_start_day);
        let prev_to = if as_of == pe {
            prev_date
        } else {
            (prev_ps + (as_of - ps)).min(prev_date)
        };
        let (prev_from, prev_to) = (iso(prev_ps), iso(prev_to));
        let prev_entries = self.list_active_entries_in_range(&prev_from, &prev_to)?;

        let title_format = if ps.year() == today.year() {
            "%B"
        } else {
            "%B %Y"
        };
        Ok(MonthSnapshot {
            budget: compute_budget(as_of, &setting, &rules, &entries, 0),
            title: ps.format(title_format).to_string(),
            is_current: pe >= today,
            total_spent: report_total(&entries, &from, &to),
            bills_to_come: fixed_bills_total(ps, pe, &rules_to_come),
            previous_label: prev_ps.format("%B").to_string(),
            previous_total: Some(report_total(&prev_entries, &prev_from, &prev_to))
                .filter(|t| *t > 0),
            older_date: self.has_active_entry_before(&from)?.then(|| iso(prev_date)),
            newer_date: (pe < today).then(|| iso(pe + chrono::Duration::days(1))),
            category_breakdown: build_category_breakdown(&entries),
            date_from: from,
            date_to: to,
        })
    }

    fn has_active_entry_before(&self, iso_date: &str) -> Result<bool, SisaError> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL AND spent_on < ?2)",
                params![self.active_user_id()?, iso_date],
                |r| r.get(0),
            )
            .map_err(map_db)
    }

    fn list_active_entries_filtered(
        &self,
        query: &str,
        date_from: Option<&str>,
        date_to: Option<&str>,
        category_id: Option<&str>,
    ) -> Result<Vec<Entry>, SisaError> {
        let uid = self.active_user_id()?;
        let trimmed = query.trim();
        let mut sql = String::from(
            "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                    is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
             FROM entries
             WHERE user_id = ?1 AND deleted_at IS NULL",
        );
        let mut bind_vals: Vec<String> = vec![uid];
        if let Some(from) = date_from.filter(|s| is_valid_iso_date(s)) {
            bind_vals.push(from.to_string());
            sql.push_str(&format!(" AND spent_on >= ?{}", bind_vals.len()));
        }
        if let Some(to) = date_to.filter(|s| is_valid_iso_date(s)) {
            bind_vals.push(to.to_string());
            sql.push_str(&format!(" AND spent_on <= ?{}", bind_vals.len()));
        }
        if let Some(cat) = category_id.filter(|c| is_valid_category(c)) {
            bind_vals.push(cat.to_string());
            sql.push_str(&format!(" AND category_id = ?{}", bind_vals.len()));
        }
        if !trimmed.is_empty() {
            let escaped = trimmed
                .to_lowercase()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            bind_vals.push(format!("%{escaped}%"));
            sql.push_str(&format!(
                " AND LOWER(name) LIKE ?{} ESCAPE '\\'",
                bind_vals.len()
            ));
        }
        sql.push_str(" ORDER BY spent_on DESC, created_at DESC");

        let mut stmt = self.conn.prepare(&sql).map_err(map_db)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(bind_vals.iter()), row_to_entry)
            .map_err(map_db)?;
        let mut entries = rows.collect::<Result<Vec<_>, _>>().map_err(map_db)?;
        if category_id == Some(UNCATEGORIZED) {
            entries.retain(|e| !e.category_id.as_deref().is_some_and(is_valid_category));
        }
        Ok(entries)
    }

    /// Single-query filtered history returning grouped day/name views plus spending totals.
    pub fn history_filtered(
        &self,
        query: &str,
        date_from: Option<&str>,
        date_to: Option<&str>,
        category_id: Option<&str>,
        today: NaiveDate,
    ) -> Result<HistorySnapshot, SisaError> {
        let entries = self.list_active_entries_filtered(query, date_from, date_to, category_id)?;
        let entry_count = entries.len() as i64;
        let total_spent: i64 = entries
            .iter()
            .filter(|e| counts_in_report(e))
            .map(|e| e.amount)
            .sum();
        let name_groups = group_entries_by_name(&entries);
        let day_groups = group_entries_by_day(entries, today);
        Ok(HistorySnapshot {
            day_groups,
            name_groups,
            total_spent,
            entry_count,
        })
    }

    pub fn history_by_day(
        &self,
        query: &str,
        today: NaiveDate,
    ) -> Result<Vec<HistoryDayGroup>, SisaError> {
        // Keep imported entries marked `excluded_from_stats` visible in History per PRD §8.3.
        let entries = self.list_active_entries_filtered(query, None, None, None)?;
        Ok(group_entries_by_day(entries, today))
    }

    pub fn history_by_name(&self, query: &str) -> Result<Vec<HistoryNameGroup>, SisaError> {
        let entries = self.list_active_entries_filtered(query, None, None, None)?;
        Ok(group_entries_by_name(&entries))
    }

    pub fn export_csv(&self) -> Result<String, SisaError> {
        let entries = self.list_active_entries()?;
        Ok(write_entries_csv(entries.iter().map(|e| CsvEntryRow {
            id: &e.id,
            spent_on: &e.spent_on,
            name: &e.name,
            amount: e.amount,
            category_id: e.category_id.as_deref().unwrap_or(""),
            source: &e.source,
            is_estimate: e.is_estimate,
            excluded_from_stats: e.excluded_from_stats,
        })))
    }

    pub fn pending_sync_count(&self) -> Result<i64, SisaError> {
        let uid = self.active_user_id()?;
        self.conn
            .query_row(
                "SELECT
                   (SELECT COUNT(*) FROM users WHERE id = ?1 AND dirty = 1) +
                   (SELECT COUNT(*) FROM period_settings WHERE user_id = ?1 AND dirty = 1) +
                   (SELECT COUNT(*) FROM category_rules WHERE user_id = ?1 AND dirty = 1) +
                   (SELECT COUNT(*) FROM entries WHERE user_id = ?1 AND dirty = 1) +
                   (SELECT COUNT(*) FROM recurring_rules WHERE user_id = ?1 AND dirty = 1) +
                   (SELECT COUNT(*) FROM no_spend_days WHERE user_id = ?1 AND dirty = 1)",
                params![uid],
                |r| r.get(0),
            )
            .map_err(map_db)
    }

    pub fn build_sync_payload(&self) -> Result<SyncPayload, SisaError> {
        let uid = self.active_user_id()?;
        let since_seq = self
            .get_meta("server_seq")?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        let settings: Option<UserSettings> = self
            .conn
            .query_row(
                "SELECT id, username, monthly_budget, period_start_day, buffer_percent, updated_at
                 FROM users WHERE id = ?1 AND dirty = 1",
                params![uid],
                |r| {
                    Ok(UserSettings {
                        user_id: r.get(0)?,
                        username: r.get(1)?,
                        monthly_budget: r.get(2)?,
                        period_start_day: r.get(3)?,
                        buffer_percent: r.get(4)?,
                        updated_at: r.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(map_db)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at
                 FROM period_settings WHERE user_id = ?1 AND dirty = 1",
            )
            .map_err(map_db)?;
        let period_settings = stmt
            .query_map(params![uid], |r| {
                Ok(PeriodSetting {
                    user_id: r.get(0)?,
                    period_start: r.get(1)?,
                    monthly_budget: r.get(2)?,
                    buffer_percent: r.get(3)?,
                    period_start_day: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT user_id, keyword, category_id, updated_at
                 FROM category_rules WHERE user_id = ?1 AND dirty = 1",
            )
            .map_err(map_db)?;
        let category_rules = stmt
            .query_map(params![uid], |r| {
                Ok(CategoryRule {
                    user_id: r.get(0)?,
                    keyword: r.get(1)?,
                    category_id: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                        is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
                 FROM entries WHERE user_id = ?1 AND dirty = 1",
            )
            .map_err(map_db)?;
        let entries = stmt
            .query_map(params![uid], row_to_entry)
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                 FROM recurring_rules WHERE user_id = ?1 AND dirty = 1",
            )
            .map_err(map_db)?;
        let recurring_rules = stmt
            .query_map(params![uid], row_to_recurring)
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT user_id, day, updated_at, deleted_at
                 FROM no_spend_days WHERE user_id = ?1 AND dirty = 1",
            )
            .map_err(map_db)?;
        let no_spend_days = stmt
            .query_map(params![uid], |r| {
                Ok(NoSpendDay {
                    user_id: r.get(0)?,
                    day: r.get(1)?,
                    updated_at: r.get(2)?,
                    deleted_at: r.get(3)?,
                })
            })
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;

        Ok(SyncPayload {
            since_seq,
            settings,
            period_settings,
            category_rules,
            entries,
            recurring_rules,
            no_spend_days,
        })
    }

    pub fn apply_sync_response(
        &mut self,
        pushed_payload: &SyncPayload,
        resp: &SyncResponse,
    ) -> Result<i64, SisaError> {
        let uid = self.active_user_id()?;
        let synced_at = now_rfc3339();
        let mut pulled = 0i64;

        // Run dirty clearing, pulled LWW updates, and server_seq bump inside ONE atomic transaction.
        let tx = self.conn.transaction().map_err(map_db)?;

        // Clear dirty flags only where local updated_at still matches what we pushed (prevents losing edits made mid-sync).
        if let Some(ref s) = pushed_payload.settings {
            tx.execute(
                "UPDATE users SET dirty = 0 WHERE id = ?1 AND updated_at = ?2",
                params![uid, s.updated_at],
            )
            .map_err(map_db)?;
        }
        for p in &pushed_payload.period_settings {
            tx.execute(
                "UPDATE period_settings SET dirty = 0 WHERE user_id = ?1 AND period_start = ?2 AND updated_at = ?3",
                params![uid, p.period_start, p.updated_at],
            )
            .map_err(map_db)?;
        }
        for r in &pushed_payload.category_rules {
            tx.execute(
                "UPDATE category_rules SET dirty = 0 WHERE user_id = ?1 AND keyword = ?2 AND updated_at = ?3",
                params![uid, r.keyword, r.updated_at],
            )
            .map_err(map_db)?;
        }
        for e in &pushed_payload.entries {
            tx.execute(
                "UPDATE entries SET dirty = 0 WHERE id = ?1 AND user_id = ?2 AND updated_at = ?3",
                params![e.id, uid, e.updated_at],
            )
            .map_err(map_db)?;
        }
        for r in &pushed_payload.recurring_rules {
            tx.execute(
                "UPDATE recurring_rules SET dirty = 0 WHERE id = ?1 AND user_id = ?2 AND updated_at = ?3",
                params![r.id, uid, r.updated_at],
            )
            .map_err(map_db)?;
        }
        for d in &pushed_payload.no_spend_days {
            tx.execute(
                "UPDATE no_spend_days SET dirty = 0 WHERE user_id = ?1 AND day = ?2 AND updated_at = ?3",
                params![uid, d.day, d.updated_at],
            )
            .map_err(map_db)?;
        }

        // Apply pulled rows only if strictly newer chronologically (DateTime<Utc>).
        if let Some(ref s) = resp.settings {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM users WHERE id = ?1",
                    params![uid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&s.updated_at, t))
            {
                tx.execute(
                    "UPDATE users SET monthly_budget = ?1, period_start_day = ?2, buffer_percent = ?3, updated_at = ?4, dirty = 0
                     WHERE id = ?5",
                    params![s.monthly_budget, s.period_start_day, s.buffer_percent, s.updated_at, uid],
                )
                .map_err(map_db)?;
                pulled += 1;
            }
        }
        for p in &resp.period_settings {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM period_settings WHERE user_id = ?1 AND period_start = ?2",
                    params![uid, p.period_start],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&p.updated_at, t))
            {
                tx.execute(
                    "INSERT INTO period_settings (user_id, period_start, monthly_budget, buffer_percent, period_start_day, updated_at, dirty)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
                     ON CONFLICT(user_id, period_start) DO UPDATE SET
                       monthly_budget = excluded.monthly_budget,
                       buffer_percent = excluded.buffer_percent,
                       period_start_day = excluded.period_start_day,
                       updated_at = excluded.updated_at,
                       dirty = 0",
                    params![uid, p.period_start, p.monthly_budget, p.buffer_percent, p.period_start_day, p.updated_at],
                )
                .map_err(map_db)?;
                pulled += 1;
            }
        }
        for r in &resp.category_rules {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM category_rules WHERE user_id = ?1 AND keyword = ?2",
                    params![uid, r.keyword],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&r.updated_at, t))
            {
                tx.execute(
                    "INSERT INTO category_rules (user_id, keyword, category_id, updated_at, dirty)
                     VALUES (?1, ?2, ?3, ?4, 0)
                     ON CONFLICT(user_id, keyword) DO UPDATE SET
                       category_id = excluded.category_id,
                       updated_at = excluded.updated_at,
                       dirty = 0",
                    params![uid, r.keyword, r.category_id, r.updated_at],
                )
                .map_err(map_db)?;
                pulled += 1;
            }
        }
        for e in &resp.entries {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM entries WHERE id = ?1 AND user_id = ?2",
                    params![e.id, uid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&e.updated_at, t))
            {
                upsert_entry_row_on(&tx, e, false)?;
                pulled += 1;
            }
        }
        for r in &resp.recurring_rules {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM recurring_rules WHERE id = ?1 AND user_id = ?2",
                    params![r.id, uid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&r.updated_at, t))
            {
                upsert_recurring_row_on(&tx, r, false)?;
                pulled += 1;
            }
        }
        for d in &resp.no_spend_days {
            let local_ts: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM no_spend_days WHERE user_id = ?1 AND day = ?2",
                    params![uid, d.day],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if local_ts
                .as_deref()
                .is_none_or(|t| is_newer_ts(&d.updated_at, t))
            {
                tx.execute(
                    "INSERT INTO no_spend_days (user_id, day, updated_at, deleted_at, dirty)
                     VALUES (?1, ?2, ?3, ?4, 0)
                     ON CONFLICT(user_id, day) DO UPDATE SET
                       updated_at = excluded.updated_at,
                       deleted_at = excluded.deleted_at,
                       dirty = 0",
                    params![uid, d.day, d.updated_at, d.deleted_at],
                )
                .map_err(map_db)?;
                pulled += 1;
            }
        }

        set_meta_on(&tx, "server_seq", &resp.server_seq.to_string())?;
        set_meta_on(&tx, "last_synced_at", &synced_at)?;
        tx.commit().map_err(map_db)?;
        self.invalidate_caches();
        Ok(pulled)
    }
}

fn group_entries_by_day(entries: Vec<Entry>, today: NaiveDate) -> Vec<HistoryDayGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, Vec<Entry>> = HashMap::new();
    for e in entries {
        if !grouped.contains_key(&e.spent_on) {
            order.push(e.spent_on.clone());
        }
        grouped.entry(e.spent_on.clone()).or_default().push(e);
    }

    let today_s = today.format("%Y-%m-%d").to_string();
    let yest_s = (today - chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();

    order
        .into_iter()
        .map(|date| {
            let items = grouped.remove(&date).unwrap_or_default();
            let total = items
                .iter()
                .filter(|e| counts_in_report(e))
                .map(|e| e.amount)
                .sum();
            let label = if date == today_s {
                "Today".to_string()
            } else if date == yest_s {
                "Yesterday".to_string()
            } else if let Ok(d) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") {
                d.format("%a, %-d %b").to_string()
            } else {
                date.clone()
            };
            HistoryDayGroup {
                date,
                label,
                total,
                entries: items,
            }
        })
        .collect()
}

fn group_entries_by_name(entries: &[Entry]) -> Vec<HistoryNameGroup> {
    let mut grouped: HashMap<String, HistoryNameGroup> = HashMap::new();
    for e in entries {
        let key = e.name.to_lowercase();
        let item = grouped.entry(key).or_insert_with(|| HistoryNameGroup {
            name: e.name.clone(),
            category_id: e.category_id.clone(),
            count: 0,
            total: 0,
        });
        item.count += 1;
        if counts_in_report(e) {
            item.total += e.amount;
        }
    }
    let mut out: Vec<HistoryNameGroup> = grouped.into_values().collect();
    out.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));
    out
}

fn set_meta_on(conn: &Connection, key: &str, value: &str) -> Result<(), SisaError> {
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(map_db)?;
    Ok(())
}

fn upsert_entry_row_on(conn: &Connection, entry: &Entry, dirty: bool) -> Result<(), SisaError> {
    conn.execute(
        "INSERT INTO entries (id, user_id, name, amount, category_id, spent_on, recurring_id,
                              is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats, dirty)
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
           dirty = excluded.dirty",
        params![
            entry.id,
            entry.user_id,
            entry.name,
            entry.amount,
            entry.category_id,
            entry.spent_on,
            entry.recurring_id,
            i32::from(entry.is_estimate),
            entry.source,
            entry.created_at,
            entry.updated_at,
            entry.deleted_at,
            i32::from(entry.excluded_from_stats),
            i32::from(dirty)
        ],
    )
    .map_err(map_db)?;
    Ok(())
}

fn upsert_recurring_row_on(
    conn: &Connection,
    rule: &RecurringRule,
    dirty: bool,
) -> Result<(), SisaError> {
    conn.execute(
        "INSERT INTO recurring_rules (id, user_id, name, amount, day_of_month, category_id,
                                      is_active, effective_from, effective_until, updated_at, deleted_at, dirty)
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
           dirty = excluded.dirty",
        params![
            rule.id,
            rule.user_id,
            rule.name,
            rule.amount,
            rule.day_of_month,
            rule.category_id,
            i32::from(rule.is_active),
            rule.effective_from,
            rule.effective_until,
            rule.updated_at,
            rule.deleted_at,
            i32::from(dirty)
        ],
    )
    .map_err(map_db)?;
    Ok(())
}

fn row_to_entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        user_id: r.get(1)?,
        name: r.get(2)?,
        amount: r.get(3)?,
        category_id: r.get(4)?,
        spent_on: r.get(5)?,
        recurring_id: r.get(6)?,
        is_estimate: r.get::<_, i32>(7)? != 0,
        source: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        deleted_at: r.get(11)?,
        excluded_from_stats: r.get::<_, i32>(12)? != 0,
    })
}

fn row_to_recurring(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecurringRule> {
    Ok(RecurringRule {
        id: r.get(0)?,
        user_id: r.get(1)?,
        name: r.get(2)?,
        amount: r.get(3)?,
        day_of_month: r.get(4)?,
        category_id: r.get(5)?,
        is_active: r.get::<_, i32>(6)? != 0,
        effective_from: r.get(7)?,
        effective_until: r.get(8)?,
        updated_at: r.get(9)?,
        deleted_at: r.get(10)?,
    })
}

fn map_db(err: rusqlite::Error) -> SisaError {
    SisaError::Storage(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_category_learns_user_rule_and_undo_restores_entry() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let entry = store
            .add_entry("Kiran Merchant", 20_000, None, "2026-12-17", "text", false)
            .unwrap();
        assert_eq!(entry.category_id, None);

        let updated = store.set_entry_category(&entry.id, "meal").unwrap();
        assert_eq!(updated.category_id.as_deref(), Some("meal"));

        // Next time the same merchant name is typed, category fills itself automatically.
        let second = store
            .add_entry("Kiran Merchant", 22_000, None, "2026-12-17", "text", false)
            .unwrap();
        assert_eq!(second.category_id.as_deref(), Some("meal"));

        // Delete & restore (Undo).
        store.delete_entry(&second.id).unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 1);
        store.restore_entry(&second.id).unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 2);
    }

    #[test]
    fn editing_this_month_leaves_past_month_unchanged() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();

        let nov = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();

        store.update_settings(Some(2_000_000), 10, 1, nov).unwrap();
        store.update_settings(Some(3_000_000), 20, 1, dec).unwrap();

        let nov_snap = store.get_effective_period_setting(nov).unwrap();
        let dec_snap = store.get_effective_period_setting(dec).unwrap();
        assert_eq!(nov_snap.monthly_budget, Some(2_000_000));
        assert_eq!(nov_snap.buffer_percent, 10);
        assert_eq!(dec_snap.monthly_budget, Some(3_000_000));
        assert_eq!(dec_snap.buffer_percent, 20);
    }

    #[test]
    fn recurring_bill_charges_exactly_once_per_period() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store
            .save_recurring_rule(
                None,
                "Kos",
                750_000,
                1,
                Some("bills".to_string()),
                true,
                dec,
            )
            .unwrap();
        // Calling materialize multiple times must never duplicate.
        let added = store.materialize_recurring_for_period(dec).unwrap();
        assert_eq!(added, 0);
        let entries = store.list_active_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source, "recurring");
    }

    #[test]
    fn repeat_chips_and_gap_days_work() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store.update_settings(Some(2_500_000), 10, 1, dec).unwrap();
        store
            .add_entry(
                "Kopi susu",
                18_000,
                Some("coffee".to_string()),
                "2026-12-14",
                "text",
                false,
            )
            .unwrap();
        store
            .add_entry(
                "Kopi susu",
                18_000,
                Some("coffee".to_string()),
                "2026-12-15",
                "text",
                false,
            )
            .unwrap();
        let chips = store.repeat_chips_with_amounts(dec).unwrap();
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].label, "Kopi 18k");
        assert_eq!(chips[0].amount, 18_000);

        let home = store.home_snapshot(dec, 0).unwrap();
        assert!(home.gap_days.contains(&"2026-12-16".to_string()));
        assert_eq!(home.gap_estimate, 18_000);
        // Bank-import fee rows must never pollute repeat chips.
        store
            .add_entry(
                "Biaya transfer",
                2_500,
                Some("bills".to_string()),
                "2026-12-15",
                "import",
                false,
            )
            .unwrap();
        let chips_after_import = store.repeat_chips_with_amounts(dec).unwrap();
        assert!(
            chips_after_import
                .iter()
                .all(|c| c.name != "Biaya transfer")
        );
        store.mark_no_spend(&home.gap_days).unwrap();
        let home_after = store.home_snapshot(dec, 0).unwrap();
        assert!(home_after.gap_days.is_empty());
    }

    #[test]
    fn recurring_bill_edit_day_no_duplicate_and_preserves_past_month() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let nov = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store.update_settings(Some(2_500_000), 10, 1, nov).unwrap();
        let rule = store
            .save_recurring_rule(
                None,
                "Kos",
                750_000,
                1,
                Some("bills".to_string()),
                true,
                nov,
            )
            .unwrap();

        // Editing day_of_month in same period does not duplicate.
        let edited_nov = store
            .save_recurring_rule(
                Some(rule.id.clone()),
                "Kos",
                750_000,
                10,
                Some("bills".to_string()),
                true,
                nov,
            )
            .unwrap();
        let nov_recurring_count = store
            .list_active_entries()
            .unwrap()
            .iter()
            .filter(|e| e.source == "recurring")
            .count();
        assert_eq!(nov_recurring_count, 1);

        // Raising the bill in December leaves November's fixed bills at 750k.
        store
            .save_recurring_rule(
                Some(edited_nov.id),
                "Kos",
                900_000,
                1,
                Some("bills".to_string()),
                true,
                dec,
            )
            .unwrap();
        assert_eq!(
            store.month_snapshot(nov, nov).unwrap().budget.fixed_bills,
            750_000
        );
        assert_eq!(
            store.month_snapshot(dec, dec).unwrap().budget.fixed_bills,
            900_000
        );

        // Recurring bill alone must NOT trigger gap days for a fresh month.
        assert!(store.home_snapshot(dec, 0).unwrap().gap_days.is_empty());
    }

    #[test]
    fn excluded_entries_stay_in_history_but_out_of_totals() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let mut excl = store
            .add_entry(
                "Excluded import",
                500_000,
                Some("bills".to_string()),
                "2026-12-17",
                "import",
                false,
            )
            .unwrap();
        excl.excluded_from_stats = true;
        store.upsert_entry_row(&excl, false).unwrap();

        let by_day = store.history_by_day("", dec).unwrap();
        assert_eq!(by_day.len(), 1);
        assert_eq!(by_day[0].entries.len(), 1);
        assert_eq!(by_day[0].total, 0);

        let by_name = store.history_by_name("").unwrap();
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].total, 0);
    }

    #[test]
    fn preview_input_is_readonly_and_sync_lww_uses_strict_utc() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store.update_settings(Some(2_500_000), 10, 1, dec).unwrap();
        store
            .save_recurring_rule(
                None,
                "Kos",
                900_000,
                1,
                Some("bills".to_string()),
                true,
                dec,
            )
            .unwrap();
        let preview = store.preview_input_and_budget("kopi 18", dec).unwrap();
        assert!(preview.parsed.has_any_amount);
        assert_eq!(preview.budget.spent_today, 18_000);

        // Save entry with millis timestamp; older whole-second string must NOT overwrite it.
        let mut newer = store
            .add_entry(
                "Kopi",
                18_000,
                Some("coffee".to_string()),
                "2026-12-17",
                "text",
                false,
            )
            .unwrap();
        newer.updated_at = "2026-12-27T12:00:00.500Z".to_string();
        store.upsert_entry_row(&newer, true).unwrap();

        let mut stale = newer.clone();
        stale.amount = 99_000;
        stale.updated_at = "2026-12-27T12:00:00Z".to_string(); // ASCII '.' < 'Z'

        let payload = SyncPayload {
            since_seq: 0,
            settings: None,
            period_settings: Vec::new(),
            category_rules: Vec::new(),
            entries: Vec::new(),
            recurring_rules: Vec::new(),
            no_spend_days: Vec::new(),
        };
        let resp = SyncResponse {
            server_seq: 5,
            settings: None,
            period_settings: Vec::new(),
            category_rules: Vec::new(),
            entries: vec![stale],
            recurring_rules: Vec::new(),
            no_spend_days: Vec::new(),
        };
        let pulled = store.apply_sync_response(&payload, &resp).unwrap();
        assert_eq!(pulled, 0);
        assert_eq!(store.get_entry(&newer.id).unwrap().amount, 18_000);

        // Tie timestamp must not inflate pulled count.
        let mut tie = newer.clone();
        tie.updated_at = "2026-12-27T12:00:00.500Z".to_string();
        let resp_tie = SyncResponse {
            server_seq: 6,
            entries: vec![tie],
            ..resp
        };
        assert_eq!(store.apply_sync_response(&payload, &resp_tie).unwrap(), 0);
    }

    #[test]
    fn history_escapes_sql_like_wildcards() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store
            .add_entry("Discount 50%", 10_000, None, "2026-12-17", "text", false)
            .unwrap();
        store
            .add_entry("Other item", 20_000, None, "2026-12-17", "text", false)
            .unwrap();
        let found = store.history_by_day("50%", dec).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entries[0].name, "Discount 50%");
    }

    #[test]
    fn storage_rejects_invalid_spent_on_dates() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        assert!(
            store
                .add_entry("Kopi", 18_000, None, "2026-99-99", "text", false)
                .is_err()
        );
        assert!(store.mark_no_spend(&["bad-date".to_string()]).is_err());
    }

    #[test]
    fn history_filtered_by_date_range_and_category() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let dec = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        store
            .add_entry(
                "Kopi Nov",
                15_000,
                Some("coffee".into()),
                "2026-11-20",
                "text",
                false,
            )
            .unwrap();
        store
            .add_entry(
                "Kopi Dec",
                20_000,
                Some("coffee".into()),
                "2026-12-10",
                "text",
                false,
            )
            .unwrap();
        store
            .add_entry(
                "Mie Dec",
                25_000,
                Some("meal".into()),
                "2026-12-11",
                "text",
                false,
            )
            .unwrap();
        store
            .add_entry(
                "Tarik tunai",
                100_000,
                Some("transfer".into()),
                "2026-12-12",
                "text",
                false,
            )
            .unwrap();

        let dec_only = store
            .history_filtered("", Some("2026-12-01"), Some("2026-12-31"), None, dec)
            .unwrap();
        assert_eq!(dec_only.entry_count, 3);
        // Transfer is visible in history yet excluded from spending total.
        assert_eq!(dec_only.total_spent, 45_000);

        let dec_coffee = store
            .history_filtered(
                "",
                Some("2026-12-01"),
                Some("2026-12-31"),
                Some("coffee"),
                dec,
            )
            .unwrap();
        assert_eq!(dec_coffee.entry_count, 1);
        assert_eq!(dec_coffee.total_spent, 20_000);
    }

    fn report_store() -> Store {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        store
    }

    fn day(iso: &str) -> NaiveDate {
        NaiveDate::parse_from_str(iso, "%Y-%m-%d").unwrap()
    }

    fn spend(store: &mut Store, amount: i64, category: Option<&str>, on: &str) {
        store
            .add_entry("Item", amount, category.map(Into::into), on, "text", false)
            .unwrap();
    }

    #[test]
    fn month_report_total_matches_history_and_home() {
        let mut store = report_store();
        let today = day("2026-12-17");
        store
            .update_settings(Some(2_500_000), 10, 1, today)
            .unwrap();
        for (name, amount, dom) in [("Kos", 750_000, 1), ("Internet", 150_000, 25)] {
            store
                .save_recurring_rule(None, name, amount, dom, None, true, today)
                .unwrap();
        }
        spend(&mut store, 40_000, Some("coffee"), "2026-12-05");
        spend(&mut store, 60_000, None, "2026-12-17");
        spend(&mut store, 500_000, Some("transfer"), "2026-12-06");

        let month = store.month_snapshot(today, today).unwrap();
        assert_eq!(month.total_spent, 850_000);
        assert_eq!(month.bills_to_come, 150_000);
        // Spent, still to be billed and left always add up to the cap.
        assert_eq!(
            month.total_spent + month.bills_to_come + month.budget.left_month,
            2_500_000
        );
        assert_eq!(
            store.home_snapshot(today, 0).unwrap().month_spent,
            month.total_spent
        );
        let codes: Vec<&str> = month
            .category_breakdown
            .iter()
            .map(|c| c.category_id.as_str())
            .collect();
        assert_eq!(codes, ["bills", UNCATEGORIZED, "coffee"]);
        for cat in &month.category_breakdown {
            let history = store
                .history_filtered(
                    "",
                    Some(&month.date_from),
                    Some(&month.date_to),
                    Some(&cat.category_id),
                    today,
                )
                .unwrap();
            assert_eq!(history.total_spent, cat.amount, "{}", cat.category_id);
        }
    }

    #[test]
    fn month_report_compares_the_same_days_and_browses_periods() {
        let mut store = report_store();
        spend(&mut store, 10_000, Some("meal"), "2026-11-10");
        spend(&mut store, 90_000, Some("meal"), "2026-11-20");
        spend(&mut store, 30_000, Some("meal"), "2026-12-02");
        let today = day("2026-12-17");

        let dec = store.month_snapshot(today, today).unwrap();
        assert!(dec.is_current && dec.newer_date.is_none());
        assert_eq!(dec.previous_total, Some(10_000));

        let older = day(dec.older_date.as_deref().unwrap());
        let nov = store.month_snapshot(today, older).unwrap();
        assert_eq!((nov.title.as_str(), nov.total_spent), ("November", 100_000));
        assert!(!nov.is_current);
        assert_eq!((nov.previous_total, nov.older_date), (None, None));
        assert_eq!(nov.newer_date.as_deref(), Some("2026-12-01"));

        // Closed months compare in full, and other years carry the year.
        let january = day("2027-01-05");
        let dec = store.month_snapshot(january, today).unwrap();
        assert_eq!(dec.previous_total, Some(100_000));
        assert_eq!(dec.title, "December 2026");
    }

    #[test]
    fn month_report_handles_short_months_custom_start_and_empty_data() {
        let mut store = report_store();
        let mar30 = day("2026-03-30");
        let empty = store.month_snapshot(mar30, mar30).unwrap();
        assert_eq!((empty.total_spent, empty.older_date), (0, None));
        assert!(empty.category_breakdown.is_empty());

        spend(&mut store, 5_000, Some("meal"), "2026-02-28");
        let march = store.month_snapshot(mar30, mar30).unwrap();
        assert_eq!(march.previous_total, Some(5_000));

        let mut store = report_store();
        let today = day("2026-12-10");
        store
            .update_settings(None, 10, 25, day("2026-11-26"))
            .unwrap();
        spend(&mut store, 7_000, Some("meal"), "2026-11-25");
        spend(&mut store, 8_000, Some("meal"), "2026-11-24");
        let month = store.month_snapshot(today, today).unwrap();
        assert_eq!(
            (month.date_from.as_str(), month.total_spent),
            ("2026-11-25", 7_000)
        );
    }
}
