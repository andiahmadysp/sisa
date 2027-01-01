use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::budget::{
    build_category_breakdown, build_week_bars, clamp_day_in_month, compute_budget,
    compute_gap_estimate, counted_total, counts_in_report, find_gap_days, is_fixed_bill,
    is_newer_ts, is_rule_effective_in_period, is_valid_iso_date, jakarta_today, now_rfc3339,
    period_bounds, recurring_charge_date, recurring_charge_month, recurring_entry_id,
    report_category,
};
use crate::categories::{
    UserRuleMatcher, categorize_with_matcher, default_categories, is_valid_category, normalize_text,
};
use crate::export::{CsvEntryRow, write_entries_csv};
use crate::models::{
    CategoryInfo, CategoryRule, Entry, EntryFilter, ExportPreview, ExportSheets, HistoryDayGroup,
    HistoryNameGroup, HistorySnapshot, HomeSnapshot, InputEvent, InputMetricsSummary, InputPreview,
    NoSpendDay, Period, PeriodSetting, RecurringRule, RepeatChip, SpendingReport, SyncPayload,
    SyncResponse, UserSettings,
};
use crate::money::{SisaError, format_short_plain};
use crate::parser::{evaluate_voice_candidates_with_matcher, parse_input_with_matcher};

const SPENT_ON_DATES: &str = "Spent on these dates";

/// Stamp for settings nobody has saved yet, so any real saved value on the server wins the first pull.
const UNSET_SETTINGS_TS: &str = "1970-01-01T00:00:00.000Z";

/// First day of each period, keyed by day 1 of the calendar month that names it.
type MonthStarts = HashMap<NaiveDate, NaiveDate>;

fn iso(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn parse_iso(date: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

fn month_key(first: NaiveDate) -> String {
    first.format("%Y-%m").to_string()
}

/// Sorted, unique calendar months from `YYYY-MM` keys.
fn parse_months(keys: &[String]) -> Result<Vec<NaiveDate>, SisaError> {
    let months: Option<BTreeSet<NaiveDate>> = keys
        .iter()
        .map(|key| parse_iso(&format!("{key}-01")))
        .collect();
    months
        .map(|m| m.into_iter().collect())
        .ok_or_else(|| SisaError::InvalidInput("Month must be YYYY-MM".to_string()))
}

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
        let prev_uid = self.get_meta("active_user_id")?;
        if let Some(prev) = prev_uid
            && prev != user_id
        {
            // One account per device database: nothing of the previous account may stay behind.
            self.clear_for_sign_out()?;
        }
        self.conn
            .execute(
                "INSERT OR IGNORE INTO users (id, username, monthly_budget, period_start_day, buffer_percent, updated_at, dirty)
                 VALUES (?1, ?2, NULL, 1, 10, ?3, 0)",
                params![user_id, username, UNSET_SETTINGS_TS],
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
                "BEGIN IMMEDIATE;
                 DELETE FROM sync_meta;
                 DELETE FROM entries;
                 DELETE FROM category_rules;
                 DELETE FROM recurring_rules;
                 DELETE FROM no_spend_days;
                 DELETE FROM period_settings;
                 DELETE FROM users;
                 DELETE FROM categories;
                 DELETE FROM input_events;
                 DELETE FROM bank_transactions;
                 COMMIT;",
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
        let older_ps_str = older_ps.format("%Y-%m-%d").to_string();
        if (prev.monthly_budget.is_some()
            || prev.buffer_percent != 10
            || prev.period_start_day != 1)
            && older_ps_str < ps_str
        {
            self.ensure_period_snapshot_locked(&uid, &older_ps_str, &prev)?;
        }
        let prev_ps_str = prev_ps.format("%Y-%m-%d").to_string();
        // Only pin previous settings strictly before the new period_start so they never shadow it.
        if prev_ps_str < ps_str {
            self.ensure_period_snapshot_locked(&uid, &prev_ps_str, &prev)?;
        }

        self.conn
            .execute(
                "UPDATE users SET monthly_budget = ?1, buffer_percent = ?2, period_start_day = ?3,
                 updated_at = ?4, dirty = 1 WHERE id = ?5",
                params![budget, buffer, start_day, now, uid],
            )
            .map_err(map_db)?;

        let today_str = today.format("%Y-%m-%d").to_string();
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
        // Update any existing snapshot between the new period_start and today so it cannot shadow
        // the newly saved settings (and bump updated_at/dirty so sync propagates it cleanly).
        self.conn
            .execute(
                "UPDATE period_settings
                 SET monthly_budget = ?1, buffer_percent = ?2, period_start_day = ?3,
                     updated_at = ?4, dirty = 1
                 WHERE user_id = ?5 AND period_start > ?6 AND period_start <= ?7",
                params![budget, buffer, start_day, now, uid, ps_str, today_str],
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
        if amount > crate::money::MAX_RUPIAH {
            return Err(SisaError::InvalidInput("Amount is too large".to_string()));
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
        if amount > crate::money::MAX_RUPIAH {
            return Err(SisaError::InvalidInput("Amount is too large".to_string()));
        }
        if !is_valid_iso_date(spent_on) {
            return Err(SisaError::InvalidInput(
                "Date must be YYYY-MM-DD".to_string(),
            ));
        }
        let mut entry = self.get_entry(id)?;
        if (entry.recurring_id.is_some() || entry.source == "recurring") && amount != entry.amount {
            return Err(SisaError::InvalidInput(
                "Edit fixed bill amounts in Settings".to_string(),
            ));
        }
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
        if amount > crate::money::MAX_RUPIAH {
            return Err(SisaError::InvalidInput("Amount is too large".to_string()));
        }
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err(SisaError::InvalidInput("Name cannot be empty".to_string()));
        }
        let valid_cat = category_id
            .filter(|c| crate::categories::is_valid_category(c))
            .or_else(|| Some("bills".to_string()));
        let uid = self.active_user_id()?;
        let effective = self.get_effective_period_setting(today)?;
        let (ps, _pe) = period_bounds(today, effective.period_start_day);
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let prev_end_str = (ps - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let now = now_rfc3339();

        let existing: Option<RecurringRule> = match id.as_deref() {
            Some(eid) => {
                let row: Option<RecurringRule> = self
                    .conn
                    .query_row(
                        "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                         FROM recurring_rules WHERE id = ?1 AND effective_until IS NULL AND deleted_at IS NULL",
                        params![eid],
                        row_to_recurring,
                    )
                    .optional()
                    .map_err(map_db)?;
                if let Some(ref r) = row
                    && r.user_id != uid
                {
                    return Err(SisaError::InvalidInput(
                        "Recurring rule belongs to another user".to_string(),
                    ));
                }
                row
            }
            None => None,
        };

        let clamped_dom = day_of_month.clamp(1, 31);
        if is_active {
            let dup: Option<String> = self
                .conn
                .query_row(
                    "SELECT id FROM recurring_rules
                     WHERE user_id = ?1 AND deleted_at IS NULL AND effective_until IS NULL
                       AND is_active = 1 AND LOWER(TRIM(name)) = LOWER(?2)
                       AND amount = ?3 AND day_of_month = ?4
                       AND (?5 IS NULL OR id != ?5)
                     LIMIT 1",
                    params![uid, clean_name, amount, clamped_dom, id.as_deref()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_db)?;
            if dup.is_some() {
                return Err(SisaError::InvalidInput(
                    "This fixed bill already exists".to_string(),
                ));
            }
        }

        // If editing a rule that already applied to a previous period, close the old row at prev_end
        // and create a fresh rule starting this period so past months stay untouched.
        let rule_id = if let Some(mut old) = existing {
            if old.effective_from < ps_str {
                old.effective_until = Some(prev_end_str);
                old.updated_at = now.clone();
                self.upsert_recurring_row(&old, true)?;
                Uuid::new_v4().to_string()
            } else {
                old.id
            }
        } else {
            Uuid::new_v4().to_string()
        };

        let rule = RecurringRule {
            id: rule_id.clone(),
            user_id: uid.clone(),
            name: clean_name.to_string(),
            amount,
            day_of_month: clamped_dom,
            category_id: valid_cat,
            is_active,
            effective_from: ps_str,
            effective_until: None,
            updated_at: now.clone(),
            deleted_at: None,
        };
        self.upsert_recurring_row(&rule, true)?;
        self.last_materialized_key = None;
        self.materialize_recurring_for_period(today)?;
        Ok(rule)
    }

    pub fn delete_recurring_rule(&mut self, id: &str, today: NaiveDate) -> Result<(), SisaError> {
        let uid = self.active_user_id()?;
        let effective = self.get_effective_period_setting(today)?;
        let (ps, _pe) = period_bounds(today, effective.period_start_day);
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let prev_end_str = (ps - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let now = now_rfc3339();

        let existing: Option<RecurringRule> = self
            .conn
            .query_row(
                "SELECT id, user_id, name, amount, day_of_month, category_id, is_active, effective_from, effective_until, updated_at, deleted_at
                 FROM recurring_rules WHERE id = ?1 AND user_id = ?2 AND effective_until IS NULL AND deleted_at IS NULL",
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
            self.last_materialized_key = None;
            self.materialize_recurring_for_period(today)?;
        }
        Ok(())
    }

    fn upsert_recurring_row(&self, rule: &RecurringRule, dirty: bool) -> Result<(), SisaError> {
        upsert_recurring_row_on(&self.conn, rule, dirty)
    }

    /// Reconcile recurring entries for the current cycle `[ps, pe]`.
    /// Entries are keyed by `(uid, rule_id, charge_month)` so changing `period_start_day`
    /// never duplicates a bill, and any stale/orphan/duplicate recurring row inside `[ps, pe]`
    /// is soft-deleted automatically.
    pub fn materialize_recurring_for_period(&mut self, today: NaiveDate) -> Result<i64, SisaError> {
        let uid = self.active_user_id()?;
        let setting = self.get_effective_period_setting(today)?;
        let (ps, pe) = period_bounds(today, setting.period_start_day);
        let cache_key = format!("{uid}:{ps}:{pe}:{today}");
        if self.last_materialized_key.as_deref() == Some(cache_key.as_str()) {
            return Ok(0);
        }
        let rules = self.list_all_recurring_rules_for_budget()?;
        let ps_str = ps.format("%Y-%m-%d").to_string();
        let pe_str = pe.format("%Y-%m-%d").to_string();
        let now = now_rfc3339();
        let mut expected_ids = std::collections::HashSet::new();
        let mut changed_rows = 0i64;

        let tx = self.conn.transaction().map_err(map_db)?;
        for rule in rules {
            if !is_rule_effective_in_period(&rule, pe) {
                continue;
            }
            let charge_date =
                recurring_charge_date(ps, pe, setting.period_start_day, rule.day_of_month);
            if charge_date > today {
                continue;
            }
            let month_key = recurring_charge_month(charge_date);
            let eid = recurring_entry_id(&uid, &rule.id, month_key);
            let spent_on = charge_date.format("%Y-%m-%d").to_string();
            expected_ids.insert(eid.clone());

            type EntryState = (String, String, i64, Option<String>, String, Option<String>);
            let existing: Option<EntryState> = tx
                .query_row(
                    "SELECT user_id, name, amount, category_id, spent_on, deleted_at
                     FROM entries WHERE id = ?1",
                    params![eid],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()
                .map_err(map_db)?;

            match existing {
                None => {
                    tx.execute(
                        "INSERT INTO entries (id, user_id, name, amount, category_id, spent_on, recurring_id,
                                              is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats, dirty)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 'recurring', ?8, ?8, NULL, 0, 1)",
                        params![eid, uid, rule.name, rule.amount, rule.category_id, spent_on, rule.id, now],
                    )
                    .map_err(map_db)?;
                    changed_rows += 1;
                }
                Some((owner, name, amt, cat, date, deleted))
                    if owner == uid
                        && (name != rule.name
                            || amt != rule.amount
                            || cat != rule.category_id
                            || date != spent_on
                            || deleted.is_some()) =>
                {
                    tx.execute(
                        "UPDATE entries
                         SET name = ?1, amount = ?2, category_id = ?3, spent_on = ?4,
                             recurring_id = ?5, is_estimate = 0, source = 'recurring',
                             deleted_at = NULL, excluded_from_stats = 0, updated_at = ?6, dirty = 1
                         WHERE id = ?7 AND user_id = ?8",
                        params![
                            rule.name,
                            rule.amount,
                            rule.category_id,
                            spent_on,
                            rule.id,
                            now,
                            eid,
                            uid
                        ],
                    )
                    .map_err(map_db)?;
                    changed_rows += 1;
                }
                Some(_) => {}
            }
        }

        // Soft-delete any active recurring entry in `[ps, pe]` that is no longer expected
        // (covers legacy period_start-keyed duplicates, future-shifted bills, pauses, deletes, and closed rule versions).
        let stale_ids: Vec<String> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id FROM entries
                     WHERE user_id = ?1 AND recurring_id IS NOT NULL AND deleted_at IS NULL
                       AND spent_on BETWEEN ?2 AND ?3",
                )
                .map_err(map_db)?;
            let rows = stmt
                .query_map(params![uid, ps_str, pe_str], |r| r.get(0))
                .map_err(map_db)?;
            rows.collect::<Result<Vec<String>, _>>().map_err(map_db)?
        };
        for stale_id in stale_ids {
            if !expected_ids.contains(&stale_id) {
                let updated = tx
                    .execute(
                        "UPDATE entries SET deleted_at = ?1, updated_at = ?1, dirty = 1
                         WHERE id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
                        params![now, stale_id, uid],
                    )
                    .map_err(map_db)?;
                changed_rows += updated as i64;
            }
        }
        tx.commit().map_err(map_db)?;
        self.last_materialized_key = Some(cache_key);
        Ok(changed_rows)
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
        for day in days {
            if !is_valid_iso_date(day) {
                return Err(SisaError::InvalidInput(
                    "Date must be YYYY-MM-DD".to_string(),
                ));
            }
        }
        let uid = self.active_user_id()?;
        let setting = self.get_effective_period_setting(today)?;
        let entries = self.list_active_entries()?;
        let no_spend = self.list_no_spend_days()?;
        let estimate = compute_gap_estimate(today, setting.monthly_budget, &entries, &no_spend);
        if estimate <= 0 {
            self.mark_no_spend(days)?;
            return Ok(0);
        }
        let existing_estimates: std::collections::HashSet<&str> = entries
            .iter()
            .filter(|e| e.is_estimate && e.deleted_at.is_none())
            .map(|e| e.spent_on.as_str())
            .collect();
        let now = now_rfc3339();
        let tx = self.conn.transaction().map_err(map_db)?;
        for day in days {
            if existing_estimates.contains(day.as_str()) {
                continue;
            }
            let entry = Entry {
                id: Uuid::new_v4().to_string(),
                user_id: uid.clone(),
                name: "Estimated day".to_string(),
                amount: estimate,
                category_id: None,
                spent_on: day.clone(),
                recurring_id: None,
                is_estimate: true,
                source: "gap".to_string(),
                created_at: now.clone(),
                updated_at: now.clone(),
                deleted_at: None,
                excluded_from_stats: false,
            };
            upsert_entry_row_on(&tx, &entry, true)?;
        }
        tx.commit().map_err(map_db)?;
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

    /// First day of the period named after the calendar month `first` (its day 1).
    fn month_start(
        &self,
        first: NaiveDate,
        cache: &mut MonthStarts,
    ) -> Result<NaiveDate, SisaError> {
        if let Some(start) = cache.get(&first) {
            return Ok(*start);
        }
        let last_day = clamp_day_in_month(first.year(), first.month(), 31);
        let start_day = self
            .get_effective_period_setting(last_day)?
            .period_start_day
            .clamp(1, 31) as u32;
        let start = clamp_day_in_month(first.year(), first.month(), start_day);
        cache.insert(first, start);
        Ok(start)
    }

    /// Day 1 of the calendar month that names the period containing `date`.
    fn month_of(&self, date: NaiveDate, cache: &mut MonthStarts) -> Result<NaiveDate, SisaError> {
        let first = clamp_day_in_month(date.year(), date.month(), 1);
        if date >= self.month_start(first, cache)? {
            Ok(first)
        } else {
            Ok(first - Months::new(1))
        }
    }

    pub fn months_with_entries(&self, today: NaiveDate) -> Result<Vec<String>, SisaError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT spent_on FROM entries
                 WHERE user_id = ?1 AND deleted_at IS NULL AND spent_on <= ?2",
            )
            .map_err(map_db)?;
        let dates = stmt
            .query_map(params![self.active_user_id()?, iso(today)], |r| {
                r.get::<_, String>(0)
            })
            .map_err(map_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db)?;
        let mut cache = MonthStarts::new();
        let mut months = BTreeSet::from([self.month_of(today, &mut cache)?]);
        for date in dates.iter().filter_map(|d| parse_iso(d)) {
            months.insert(self.month_of(date, &mut cache)?);
        }
        Ok(months.into_iter().map(month_key).collect())
    }

    /// Inclusive date ranges to include, or none for all time. Months stop at `today`, and each
    /// one ends where the next begins, so changing the start day never hides or repeats a day.
    fn period_ranges(
        &self,
        period: &Period,
        today: NaiveDate,
    ) -> Result<Vec<(String, String)>, SisaError> {
        if !period.months.is_empty() {
            let mut cache = MonthStarts::new();
            return parse_months(&period.months)?
                .into_iter()
                .map(|first| {
                    let start = self.month_start(first, &mut cache)?;
                    let next = self.month_start(first + Months::new(1), &mut cache)?;
                    Ok((iso(start), iso((next - Days::new(1)).min(today))))
                })
                .collect();
        }
        let parse_opt = |d: &Option<String>| -> Result<Option<String>, SisaError> {
            match d.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => Ok(None),
                Some(s) if is_valid_iso_date(s) => Ok(Some(s.to_string())),
                Some(_) => Err(SisaError::InvalidInput(
                    "Date must be YYYY-MM-DD".to_string(),
                )),
            }
        };
        let from = parse_opt(&period.date_from)?;
        let to = parse_opt(&period.date_to)?;
        if let (Some(f), Some(t)) = (from.as_deref(), to.as_deref())
            && f > t
        {
            return Err(SisaError::InvalidInput(
                "Start date must be on or before end date".to_string(),
            ));
        }
        match (from, to) {
            (None, None) => Ok(Vec::new()),
            (from, to) => Ok(vec![(
                from.unwrap_or_else(|| "0000-01-01".to_string()),
                to.unwrap_or_else(|| "9999-12-31".to_string()),
            )]),
        }
    }

    /// Short name of a period and the sentence above its total.
    fn period_title(
        &self,
        period: &Period,
        today: NaiveDate,
    ) -> Result<(String, String), SisaError> {
        let months = parse_months(&period.months)?;
        let this_year = self.month_of(today, &mut MonthStarts::new())?.year();
        if let [month] = months[..] {
            let format = if month.year() == this_year {
                "%B"
            } else {
                "%B %Y"
            };
            let title = month.format(format).to_string();
            let label = if month == self.month_of(today, &mut MonthStarts::new())? {
                "Spent this month".to_string()
            } else {
                format!("Spent in {title}")
            };
            return Ok((title, label));
        }
        if let (Some(first), Some(last)) = (months.first(), months.last()) {
            let year = first.year();
            let same_year = year == last.year();
            let prefix = format!("{year}-");
            let whole_year = same_year
                && self
                    .months_with_entries(today)?
                    .iter()
                    .filter(|m| m.starts_with(&prefix))
                    .all(|m| months.iter().any(|picked| month_key(*picked) == *m));
            if whole_year {
                let label = if year == this_year {
                    "Spent this year".to_string()
                } else {
                    format!("Spent in {year}")
                };
                return Ok((year.to_string(), label));
            }
            let label = format!("Spent in {} months", months.len());
            let in_a_row = months.windows(2).all(|w| w[0] + Months::new(1) == w[1]);
            let suffix = if year == this_year {
                String::new()
            } else {
                format!(" {year}")
            };
            let title = if in_a_row && same_year {
                format!("{} – {}{suffix}", first.format("%b"), last.format("%b"))
            } else if in_a_row {
                format!("{} – {}", first.format("%b %Y"), last.format("%b %Y"))
            } else if same_year && months.len() <= 3 {
                let names: Vec<String> =
                    months.iter().map(|m| m.format("%b").to_string()).collect();
                format!("{}{suffix}", names.join(", "))
            } else {
                format!("{} months", months.len())
            };
            return Ok((title, label));
        }
        let day = |d: &Option<String>| {
            d.as_deref().and_then(parse_iso).map(|d| {
                let format = if d.year() == today.year() {
                    "%-d %b"
                } else {
                    "%-d %b %Y"
                };
                d.format(format).to_string()
            })
        };
        Ok(match (day(&period.date_from), day(&period.date_to)) {
            (None, None) => ("All time".to_string(), "Spent in total".to_string()),
            (Some(from), Some(to)) if from == to => (from, "Spent that day".to_string()),
            (Some(from), Some(to)) => (format!("{from} – {to}"), SPENT_ON_DATES.to_string()),
            (Some(from), None) => (format!("From {from}"), SPENT_ON_DATES.to_string()),
            (None, Some(to)) => (format!("Until {to}"), SPENT_ON_DATES.to_string()),
        })
    }

    /// Spending for `period`, or for the current month when it is not given.
    pub fn spending_report(
        &self,
        period: Option<Period>,
        today: NaiveDate,
    ) -> Result<SpendingReport, SisaError> {
        let period = match period {
            Some(period) => period,
            None => Period {
                months: vec![month_key(self.month_of(today, &mut MonthStarts::new())?)],
                ..Period::default()
            },
        };
        let (title, label) = self.period_title(&period, today)?;
        let filter = EntryFilter {
            period,
            ..EntryFilter::default()
        };
        let entries = self.list_active_entries_filtered(&filter, today)?;
        Ok(SpendingReport {
            title,
            label,
            total_spent: counted_total(&entries),
            category_breakdown: build_category_breakdown(&entries),
            period: filter.period,
        })
    }

    fn list_active_entries_filtered(
        &self,
        filter: &EntryFilter,
        today: NaiveDate,
    ) -> Result<Vec<Entry>, SisaError> {
        let trimmed = filter.query.trim();
        let mut sql = String::from(
            "SELECT id, user_id, name, amount, category_id, spent_on, recurring_id,
                    is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats
             FROM entries
             WHERE user_id = ?1 AND deleted_at IS NULL",
        );
        let mut bind_vals: Vec<String> = vec![self.active_user_id()?];
        let mut any_range = Vec::new();
        for (from, to) in self.period_ranges(&filter.period, today)? {
            any_range.push(format!(
                "spent_on BETWEEN ?{} AND ?{}",
                bind_vals.len() + 1,
                bind_vals.len() + 2
            ));
            bind_vals.extend([from, to]);
        }
        if !any_range.is_empty() {
            sql.push_str(&format!(" AND ({})", any_range.join(" OR ")));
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
        entries.retain(|e| {
            (filter.category_ids.is_empty()
                || filter.category_ids.iter().any(|c| c == report_category(e)))
                && filter.min_amount.is_none_or(|min| e.amount >= min)
                && filter.max_amount.is_none_or(|max| e.amount <= max)
                && !(filter.skip_fixed_bills && is_fixed_bill(e))
                && !(filter.skip_uncounted && !counts_in_report(e))
        });
        Ok(entries)
    }

    /// Single-query filtered history returning grouped day/name views plus spending totals.
    pub fn history_filtered(
        &self,
        filter: &EntryFilter,
        today: NaiveDate,
    ) -> Result<HistorySnapshot, SisaError> {
        let entries = self.list_active_entries_filtered(filter, today)?;
        let entry_count = entries.len() as i64;
        let total_spent = counted_total(&entries);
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
        let filter = EntryFilter {
            query: query.to_string(),
            ..EntryFilter::default()
        };
        Ok(self.history_filtered(&filter, today)?.day_groups)
    }

    pub fn history_by_name(&self, query: &str) -> Result<Vec<HistoryNameGroup>, SisaError> {
        let filter = EntryFilter {
            query: query.to_string(),
            ..EntryFilter::default()
        };
        let entries = self.list_active_entries_filtered(&filter, jakarta_today())?;
        Ok(group_entries_by_name(&entries))
    }

    pub fn export_preview(
        &self,
        filter: &EntryFilter,
        today: NaiveDate,
    ) -> Result<ExportPreview, SisaError> {
        let entries = self.list_active_entries_filtered(filter, today)?;
        Ok(ExportPreview {
            title: self.period_title(&filter.period, today)?.0,
            entry_count: entries.len() as i64,
            total_spent: counted_total(&entries),
        })
    }

    pub fn export_xlsx(
        &self,
        filter: &EntryFilter,
        sheets: &ExportSheets,
        today: NaiveDate,
    ) -> Result<Vec<u8>, SisaError> {
        let entries = self.list_active_entries_filtered(filter, today)?;
        let mut cache = MonthStarts::new();
        let mut months = HashMap::new();
        for date in entries.iter().filter_map(|e| parse_iso(&e.spent_on)) {
            months.insert(date, self.month_of(date, &mut cache)?);
        }
        let counted: Vec<Entry> = entries
            .iter()
            .filter(|e| counts_in_report(e))
            .cloned()
            .collect();
        crate::xlsx::build(&crate::xlsx::Export {
            title: self.period_title(&filter.period, today)?.0,
            filter,
            sheets,
            today,
            by_name: group_entries_by_name(&counted),
            entries: &entries,
            months: &months,
        })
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
        self.apply_sync_response_for(&uid, pushed_payload, resp)
    }

    pub fn apply_sync_response_for(
        &mut self,
        expected_uid: &str,
        pushed_payload: &SyncPayload,
        resp: &SyncResponse,
    ) -> Result<i64, SisaError> {
        let uid = self.active_user_id()?;
        if uid != expected_uid {
            // Account changed while /sync was in flight; discard stale response so data never mixes.
            return Err(SisaError::Unauthorized(
                "Account changed during sync".to_string(),
            ));
        }
        let prev_seq: i64 = self
            .get_meta("server_seq")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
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
            if e.user_id != uid
                || e.amount <= 0
                || e.amount > crate::money::MAX_RUPIAH
                || !is_valid_iso_date(&e.spent_on)
                || crate::budget::parse_rfc3339_utc(&e.updated_at).is_none()
            {
                continue;
            }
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
            if r.user_id != uid
                || r.amount <= 0
                || r.amount > crate::money::MAX_RUPIAH
                || !is_valid_iso_date(&r.effective_from)
                || !r.effective_until.as_deref().is_none_or(is_valid_iso_date)
                || crate::budget::parse_rfc3339_utc(&r.updated_at).is_none()
            {
                continue;
            }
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
            if d.user_id != uid
                || !is_valid_iso_date(&d.day)
                || crate::budget::parse_rfc3339_utc(&d.updated_at).is_none()
            {
                continue;
            }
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

        let next_seq = resp.server_seq.max(prev_seq).max(0);
        set_meta_on(&tx, "server_seq", &next_seq.to_string())?;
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
            item.total = item.total.saturating_add(e.amount);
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
           dirty = excluded.dirty
         WHERE entries.user_id = excluded.user_id",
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
           dirty = excluded.dirty
         WHERE recurring_rules.user_id = excluded.user_id",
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
    use crate::categories::UNCATEGORIZED;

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
            store.home_snapshot(nov, 0).unwrap().budget.fixed_bills,
            750_000
        );
        assert_eq!(
            store.home_snapshot(dec, 0).unwrap().budget.fixed_bills,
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

        let december = Period {
            months: vec!["2026-12".into()],
            ..Period::default()
        };
        let mut filter = EntryFilter {
            period: december,
            ..EntryFilter::default()
        };
        let found = store.history_filtered(&filter, day("2026-12-31")).unwrap();
        assert_eq!(found.entry_count, 3);
        // Transfer is visible in history yet excluded from spending total.
        assert_eq!(found.total_spent, 45_000);

        filter.category_ids = vec!["coffee".into()];
        let coffee = store.history_filtered(&filter, dec).unwrap();
        assert_eq!((coffee.entry_count, coffee.total_spent), (1, 20_000));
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

    fn months(keys: &[&str]) -> Period {
        Period {
            months: keys.iter().map(|k| k.to_string()).collect(),
            ..Period::default()
        }
    }

    fn dates(from: &str, to: &str) -> Period {
        Period {
            date_from: Some(from.into()),
            date_to: Some(to.into()),
            ..Period::default()
        }
    }

    fn names(store: &Store, period: Period, today: NaiveDate) -> (String, String, i64) {
        let r = store.spending_report(Some(period), today).unwrap();
        (r.title, r.label, r.total_spent)
    }

    #[test]
    fn report_total_matches_history() {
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
        spend(&mut store, 11_000, Some("coffee"), "2026-11-05");

        let report = store.spending_report(None, today).unwrap();
        assert_eq!(
            (report.title.as_str(), report.total_spent),
            ("December", 850_000)
        );
        assert_eq!(report.label, "Spent this month");
        let codes: Vec<&str> = report
            .category_breakdown
            .iter()
            .map(|c| c.category_id.as_str())
            .collect();
        assert_eq!(codes, ["bills", UNCATEGORIZED, "coffee"]);
        for cat in &report.category_breakdown {
            let filter = EntryFilter {
                period: report.period.clone(),
                category_ids: vec![cat.category_id.clone()],
                ..EntryFilter::default()
            };
            let history = store.history_filtered(&filter, today).unwrap();
            assert_eq!(history.total_spent, cat.amount, "{}", cat.category_id);
        }
    }

    #[test]
    fn report_adds_up_the_picked_months_once() {
        let mut store = report_store();
        let today = day("2026-12-17");
        spend(&mut store, 1_000, Some("meal"), "2025-11-30");
        spend(&mut store, 10_000, Some("meal"), "2026-01-31");
        spend(&mut store, 200_000, Some("meal"), "2026-10-01");
        spend(&mut store, 3_000_000, Some("coffee"), "2026-12-17");

        assert_eq!(
            store.months_with_entries(today).unwrap(),
            ["2025-11", "2026-01", "2026-10", "2026-12"]
        );
        let check = |period, title: &str, label: &str, total| {
            assert_eq!(
                names(&store, period, today),
                (title.to_string(), label.to_string(), total)
            );
        };
        // Months between the picked ones stay out, and a month picked twice counts once.
        check(
            months(&["2026-12", "2026-01", "2026-12"]),
            "Jan, Dec",
            "Spent in 2 months",
            3_010_000,
        );
        check(
            months(&["2026-10", "2026-11", "2026-12"]),
            "Oct – Dec",
            "Spent in 3 months",
            3_200_000,
        );
        check(
            months(&["2026-01", "2026-10", "2026-12"]),
            "2026",
            "Spent this year",
            3_210_000,
        );
        check(
            months(&["2025-11"]),
            "November 2025",
            "Spent in November 2025",
            1_000,
        );
        check(
            months(&["2025-12", "2026-01"]),
            "Dec 2025 – Jan 2026",
            "Spent in 2 months",
            10_000,
        );
        check(
            dates("2026-01-31", "2026-10-01"),
            "31 Jan – 1 Oct",
            "Spent on these dates",
            210_000,
        );
        check(
            dates("2026-10-01", "2026-10-01"),
            "1 Oct",
            "Spent that day",
            200_000,
        );
        check(Period::default(), "All time", "Spent in total", 3_211_000);
        assert!(
            store
                .spending_report(Some(months(&["2026-13"])), today)
                .is_err()
        );
    }

    #[test]
    fn changing_the_start_day_never_hides_or_repeats_a_day() {
        let mut store = report_store();
        store
            .update_settings(None, 10, 25, day("2026-11-26"))
            .unwrap();
        for (amount, on) in [
            (1, "2026-10-31"),
            (20, "2026-11-01"),
            (300, "2026-11-24"),
            (4_000, "2026-11-25"),
            (50_000, "2026-12-10"),
        ] {
            spend(&mut store, amount, Some("meal"), on);
        }
        let today = day("2026-12-10");
        // The period that started on 25 November is the current one.
        let current = store.spending_report(None, today).unwrap();
        assert_eq!(
            (current.title.as_str(), current.total_spent),
            ("November", 54_000)
        );
        let picked = store.months_with_entries(today).unwrap();
        let sum: i64 = picked
            .iter()
            .map(|m| names(&store, months(&[m]), today).2)
            .sum();
        assert_eq!(sum, 54_321);
        let all: Vec<&str> = picked.iter().map(String::as_str).collect();
        assert_eq!(names(&store, months(&all), today).2, 54_321);

        let empty = report_store();
        let report = empty.spending_report(None, day("2026-02-28")).unwrap();
        assert_eq!(report.total_spent, 0);
        assert!(report.category_breakdown.is_empty());
        assert_eq!(empty.months_with_entries(today).unwrap(), ["2026-12"]);
    }

    #[test]
    fn export_filters_match_the_preview() {
        let mut store = report_store();
        let today = day("2026-12-17");
        store
            .save_recurring_rule(None, "Kos", 750_000, 1, None, true, today)
            .unwrap();
        store.materialize_recurring_for_period(today).unwrap();
        spend(&mut store, 20_000, Some("coffee"), "2026-12-05");
        spend(&mut store, 90_000, None, "2026-12-06");
        spend(&mut store, 500_000, Some("transfer"), "2026-12-06");
        let count = |filter: EntryFilter| {
            let p = store.export_preview(&filter, today).unwrap();
            (p.entry_count, p.total_spent)
        };
        let all = EntryFilter::default;
        assert_eq!(count(all()), (4, 860_000));
        assert_eq!(
            count(EntryFilter {
                skip_uncounted: true,
                ..all()
            }),
            (3, 860_000)
        );
        assert_eq!(
            count(EntryFilter {
                skip_fixed_bills: true,
                ..all()
            }),
            (3, 110_000)
        );
        let amounts = EntryFilter {
            min_amount: Some(20_000),
            max_amount: Some(90_000),
            ..all()
        };
        assert_eq!(count(amounts), (2, 110_000));
        let two = EntryFilter {
            category_ids: vec!["coffee".into(), UNCATEGORIZED.into()],
            ..all()
        };
        assert_eq!(count(two), (2, 110_000));
    }

    /// Set SISA_XLSX_OUT to keep the file and open it in a spreadsheet app.
    #[test]
    fn export_xlsx_builds_a_workbook() {
        let mut store = report_store();
        let today = day("2026-12-17");
        for (name, amount, category, on) in [
            ("Latte", 28_000, Some("coffee"), "2026-12-15"),
            ("latte", 30_000, Some("coffee"), "2026-11-02"),
            (
                "=HYPERLINK(\"http://x\")",
                45_000,
                Some("meal"),
                "2026-12-16",
            ),
            ("Lunch", 35_000, None, "2026-10-09"),
            ("Cash", 500_000, Some("transfer"), "2026-12-01"),
        ] {
            store
                .add_entry(name, amount, category.map(Into::into), on, "text", false)
                .unwrap();
        }
        let sheets = ExportSheets {
            by_category: true,
            by_month: true,
            by_name: true,
        };
        let bytes = store
            .export_xlsx(&EntryFilter::default(), &sheets, today)
            .unwrap();
        assert!(bytes.starts_with(b"PK"));
        if let Ok(path) = std::env::var("SISA_XLSX_OUT") {
            std::fs::write(path, &bytes).unwrap();
        }
        // Nothing matching still makes a valid file.
        let none = EntryFilter {
            query: "nothing".into(),
            ..EntryFilter::default()
        };
        assert!(store.export_xlsx(&none, &sheets, today).is_ok());
    }

    #[test]
    fn signing_in_as_another_account_leaves_nothing_of_the_previous_one() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("user_a", "a").unwrap();
        store
            .update_settings(Some(2_000_000), 20, 25, day("2026-12-10"))
            .unwrap();
        store
            .add_entry("Kopi", 18_000, None, "2026-12-10", "text", false)
            .unwrap();
        store
            .save_recurring_rule(
                None,
                "Kos",
                750_000,
                1,
                Some("bills".to_string()),
                true,
                day("2026-12-10"),
            )
            .unwrap();
        store.mark_no_spend(&["2026-12-09".to_string()]).unwrap();
        store.set_meta("server_seq", "42").unwrap();

        store.ensure_local_user("user_b", "b").unwrap();

        assert_eq!(store.active_user_id().unwrap(), "user_b");
        assert!(store.list_active_entries().unwrap().is_empty());
        assert_eq!(store.get_meta("server_seq").unwrap(), None);
        let settings = store.get_user_settings().unwrap();
        assert_eq!(settings.user_id, "user_b");
        assert_eq!(settings.monthly_budget, None);
        assert_eq!(settings.period_start_day, 1);
        assert_eq!(settings.buffer_percent, 10);
        for table in [
            "entries",
            "period_settings",
            "category_rules",
            "recurring_rules",
            "no_spend_days",
            "categories",
        ] {
            let left: i64 = store
                .conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE user_id = 'user_a'"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "{table} still holds rows of the previous account");
        }
        let users_left: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM users WHERE id = 'user_a'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(users_left, 0);
    }

    #[test]
    fn signing_in_again_as_the_same_account_keeps_local_data() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("user_a", "a").unwrap();
        store
            .add_entry("Kopi", 18_000, None, "2026-12-10", "text", false)
            .unwrap();
        store.ensure_local_user("user_a", "a").unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 1);
    }

    #[test]
    fn first_sign_in_adopts_server_settings_older_than_login_time() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("user_a", "a").unwrap();
        let payload = store.build_sync_payload().unwrap();
        assert!(
            payload.settings.is_none(),
            "untouched defaults are never pushed"
        );

        let resp = SyncResponse {
            server_seq: 5,
            settings: Some(UserSettings {
                user_id: "user_a".into(),
                username: "a".into(),
                monthly_budget: Some(1_500_000),
                period_start_day: 28,
                buffer_percent: 20,
                updated_at: "2026-12-29T06:03:25.491Z".into(),
            }),
            period_settings: vec![],
            category_rules: vec![],
            entries: vec![],
            recurring_rules: vec![],
            no_spend_days: vec![],
        };
        let pulled = store
            .apply_sync_response_for("user_a", &payload, &resp)
            .unwrap();
        assert_eq!(pulled, 1);

        let settings = store.get_user_settings().unwrap();
        assert_eq!(settings.monthly_budget, Some(1_500_000));
        assert_eq!(settings.period_start_day, 28);
        assert_eq!(settings.buffer_percent, 20);
    }

    #[test]
    fn settings_change_earlier_start_day_is_not_shadowed_and_sync_uid_isolated() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("user_a", "a").unwrap();
        store
            .update_settings(Some(2_000_000), 10, 1, day("2026-12-01"))
            .unwrap();
        store
            .update_settings(Some(3_000_000), 20, 25, day("2026-12-10"))
            .unwrap();
        let eff = store
            .get_effective_period_setting(day("2026-12-10"))
            .unwrap();
        assert_eq!(eff.monthly_budget, Some(3_000_000));
        assert_eq!(eff.buffer_percent, 20);
        assert_eq!(eff.period_start_day, 25);

        let payload = store.build_sync_payload().unwrap();
        let mut resp = SyncResponse {
            server_seq: 10,
            settings: None,
            period_settings: vec![],
            category_rules: vec![],
            entries: vec![Entry {
                id: "foreign-entry".into(),
                user_id: "user_b".into(),
                name: "Leak".into(),
                amount: 10_000,
                category_id: Some("coffee".into()),
                spent_on: "2026-12-10".into(),
                recurring_id: None,
                is_estimate: false,
                source: "text".into(),
                created_at: "2026-12-10T01:00:00.000Z".into(),
                updated_at: "2026-12-10T01:00:00.000Z".into(),
                deleted_at: None,
                excluded_from_stats: false,
            }],
            recurring_rules: vec![],
            no_spend_days: vec![],
        };
        assert!(
            store
                .apply_sync_response_for("user_b", &payload, &resp)
                .is_err()
        );
        let pulled = store
            .apply_sync_response_for("user_a", &payload, &resp)
            .unwrap();
        assert_eq!(pulled, 0);
        assert_eq!(store.get_meta("server_seq").unwrap().as_deref(), Some("10"));

        // Stale server_seq must not rewind cursor.
        resp.server_seq = 2;
        store
            .apply_sync_response_for("user_a", &payload, &resp)
            .unwrap();
        assert_eq!(store.get_meta("server_seq").unwrap().as_deref(), Some("10"));

        // Buffer 0% persists and produces zero buffer_amount.
        let updated = store
            .update_settings(Some(1_000_000), 0, 1, day("2026-12-10"))
            .unwrap();
        assert_eq!(updated.buffer_percent, 0);
        let snap = store.home_snapshot(day("2026-12-10"), 0).unwrap();
        assert_eq!(snap.budget.buffer_percent, 0);
        assert_eq!(snap.budget.buffer_amount, 0);

        // Invalid custom period dates return an error instead of widening to all time.
        let bad_period = Period {
            months: vec![],
            date_from: Some("bad-date".into()),
            date_to: None,
        };
        assert!(store.period_ranges(&bad_period, day("2026-12-10")).is_err());
        let reversed = Period {
            months: vec![],
            date_from: Some("2026-12-10".into()),
            date_to: Some("2026-12-01".into()),
        };
        assert!(store.period_ranges(&reversed, day("2026-12-10")).is_err());
    }

    #[test]
    fn recurring_bill_cycle_changes_never_duplicate_and_clean_legacy_orphans() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let today = day("2026-12-28");
        store
            .update_settings(Some(3_000_000), 10, 1, today)
            .unwrap();
        let rule = store
            .save_recurring_rule(
                None,
                "Kos",
                750_000,
                28,
                Some("bills".to_string()),
                true,
                today,
            )
            .unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 1);

        // Changing budget cycle across multiple start days must never duplicate today's entry.
        for start_day in [25, 28, 29, 1, 15, 25] {
            store
                .update_settings(Some(3_000_000), 10, start_day, today)
                .unwrap();
            let snap = store.home_snapshot(today, 0).unwrap();
            assert_eq!(snap.budget.fixed_bills, 750_000);
            let active = store.list_active_entries().unwrap();
            assert_eq!(active.len(), 1, "start_day={start_day}");
            assert_eq!(active[0].spent_on, "2026-12-28");
            assert_eq!(store.materialize_recurring_for_period(today).unwrap(), 0);
        }

        // Simulate two legacy period_start-keyed duplicate entries on today for the same rule.
        for legacy_id in ["legacy-dup-1", "legacy-dup-2"] {
            store
                .conn
                .execute(
                    "INSERT INTO entries (id, user_id, name, amount, category_id, spent_on, recurring_id,
                                          is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats, dirty)
                     VALUES (?1, 'andi', 'Kos', 750000, 'bills', '2026-12-28', ?2, 0, 'recurring',
                             '2026-12-28T00:00:00Z', '2026-12-28T00:00:00Z', NULL, 0, 0)",
                    params![legacy_id, rule.id],
                )
                .unwrap();
        }
        assert_eq!(store.list_active_entries().unwrap().len(), 3);
        store.invalidate_caches();
        assert_eq!(store.materialize_recurring_for_period(today).unwrap(), 2);
        assert_eq!(store.list_active_entries().unwrap().len(), 1);

        // Editing amount after shifting period_start_day closes the old version without orphans or double count.
        let edited = store
            .save_recurring_rule(
                Some(rule.id.clone()),
                "Kos",
                800_000,
                28,
                Some("bills".to_string()),
                true,
                today,
            )
            .unwrap();
        let active = store.list_active_entries().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].amount, 800_000);
        assert_eq!(active[0].recurring_id.as_deref(), Some(edited.id.as_str()));
        store
            .update_settings(Some(3_000_000), 10, 1, today)
            .unwrap();
        assert_eq!(
            store.home_snapshot(today, 0).unwrap().budget.fixed_bills,
            800_000
        );
        assert_eq!(store.list_active_entries().unwrap().len(), 1);

        // Moving charge day into the future removes today's entry instead of writing a future date.
        let future = store
            .save_recurring_rule(
                Some(edited.id.clone()),
                "Kos",
                800_000,
                30,
                Some("bills".to_string()),
                true,
                today,
            )
            .unwrap();
        assert!(store.list_active_entries().unwrap().is_empty());

        // Moving back to today revives the single entry; pausing removes it; unpausing revives it.
        let today_again = store
            .save_recurring_rule(
                Some(future.id),
                "Kos",
                800_000,
                28,
                Some("bills".to_string()),
                true,
                today,
            )
            .unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 1);
        let paused = store
            .save_recurring_rule(
                Some(today_again.id),
                "Kos",
                800_000,
                28,
                Some("bills".to_string()),
                false,
                today,
            )
            .unwrap();
        assert!(store.list_active_entries().unwrap().is_empty());
        let resumed = store
            .save_recurring_rule(
                Some(paused.id),
                "Kos",
                800_000,
                28,
                Some("bills".to_string()),
                true,
                today,
            )
            .unwrap();
        assert_eq!(store.list_active_entries().unwrap().len(), 1);

        // Deleting after shifting cycle cleans up the active entry inside the current cycle.
        store
            .update_settings(Some(3_000_000), 10, 25, today)
            .unwrap();
        store.delete_recurring_rule(&resumed.id, today).unwrap();
        assert!(store.list_active_entries().unwrap().is_empty());
    }

    #[test]
    fn duplicate_active_recurring_rule_is_rejected() {
        let mut store = Store::open_in_memory().unwrap();
        store.ensure_local_user("andi", "andi").unwrap();
        let today = day("2026-12-28");
        let first = store
            .save_recurring_rule(None, "Kos", 750_000, 28, None, true, today)
            .unwrap();
        let dup = store.save_recurring_rule(None, "  kos ", 750_000, 28, None, true, today);
        assert!(matches!(dup, Err(SisaError::InvalidInput(_))));
        assert_eq!(store.list_recurring_rules().unwrap().len(), 1);
        assert_eq!(store.list_active_entries().unwrap().len(), 1);

        // Different amount is allowed, but editing it into an exact duplicate is rejected.
        let second = store
            .save_recurring_rule(None, "Kos", 800_000, 28, None, true, today)
            .unwrap();
        let edit_dup = store.save_recurring_rule(
            Some(second.id.clone()),
            "kos",
            750_000,
            28,
            None,
            true,
            today,
        );
        assert!(matches!(edit_dup, Err(SisaError::InvalidInput(_))));

        // Pausing the first rule allows activating a matching one.
        store
            .save_recurring_rule(Some(first.id), "Kos", 750_000, 28, None, false, today)
            .unwrap();
        assert!(
            store
                .save_recurring_rule(Some(second.id), "Kos", 750_000, 28, None, true, today)
                .is_ok()
        );
    }
}
