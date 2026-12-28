pub mod budget;
pub mod categories;
pub mod export;
pub mod models;
pub mod money;
pub mod parser;
#[cfg(feature = "storage")]
pub mod storage;
#[cfg(feature = "sync")]
pub mod sync;
#[cfg(feature = "storage")]
mod xlsx;

#[cfg(feature = "ffi")]
mod ffi_impl {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use chrono::NaiveDate;

    use crate::budget::{jakarta_today, now_rfc3339};
    use crate::categories;
    use crate::models::{
        AuthSession, CategoryInfo, Entry, EntryFilter, ExportPreview, ExportSheets,
        HistoryDayGroup, HistoryNameGroup, HistorySnapshot, HomeSnapshot, InputEvent,
        InputMetricsSummary, InputPreview, ParseResult, Period, RecurringRule, ReleaseInfo,
        SpendingReport, SyncResult, UserSettings, VoiceEvalResult,
    };
    use crate::money::{SisaError, floor500, format_rp, format_short_plain, format_short_rp};
    use crate::storage::Store;
    use crate::sync;

    uniffi::setup_scaffolding!();

    #[uniffi::export]
    pub fn format_rupiah(value: i64) -> String {
        format_rp(value)
    }

    #[uniffi::export]
    pub fn format_short_money(value: i64) -> String {
        format_short_plain(value)
    }

    #[uniffi::export]
    pub fn format_short_rupiah(value: i64) -> String {
        format_short_rp(value)
    }

    #[uniffi::export]
    pub fn round_down_500(value: i64) -> i64 {
        floor500(value)
    }

    #[uniffi::export]
    pub fn current_jakarta_date() -> String {
        jakarta_today().format("%Y-%m-%d").to_string()
    }

    #[uniffi::export]
    pub fn core_version() -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    #[uniffi::export]
    pub fn core_seed_keyword_count() -> u32 {
        categories::seed_dictionary_count() as u32
    }

    #[uniffi::export]
    pub fn list_default_categories() -> Vec<CategoryInfo> {
        categories::default_categories()
    }

    fn parse_date_or_today(date_iso: Option<String>) -> NaiveDate {
        date_iso
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .unwrap_or_else(jakarta_today)
    }

    /// Primary UniFFI handle used by Android Compose app (and future Wasm frontend).
    #[derive(uniffi::Object)]
    pub struct SisaCore {
        store: Mutex<Store>,
    }

    #[uniffi::export]
    impl SisaCore {
        #[uniffi::constructor]
        pub fn open(db_path: String) -> Result<Self, SisaError> {
            let store = Store::open(&PathBuf::from(db_path))?;
            Ok(Self {
                store: Mutex::new(store),
            })
        }

        pub fn ensure_user(&self, user_id: String, username: String) -> Result<(), SisaError> {
            self.lock()?.ensure_local_user(&user_id, &username)
        }

        pub fn sign_in(
            &self,
            base_url: String,
            username: String,
            password: String,
        ) -> Result<AuthSession, SisaError> {
            let session = sync::login(&base_url, &username, &password)?;
            let mut store = self.lock()?;
            store.ensure_local_user(&session.user_id, &session.username)?;
            Ok(session)
        }

        pub fn sign_out(&self, base_url: String, token: String) -> Result<(), SisaError> {
            let _ = sync::logout(&base_url, &token);
            self.lock()?.clear_for_sign_out()
        }

        pub fn sync_with_server(
            &self,
            base_url: String,
            token: String,
        ) -> Result<SyncResult, SisaError> {
            let (sync_uid, payload) = {
                let store = self.lock()?;
                let uid = store.active_user_id()?;
                (uid, store.build_sync_payload()?)
            };
            let pushed = i64::from(payload.settings.is_some())
                + payload.period_settings.len() as i64
                + payload.category_rules.len() as i64
                + payload.entries.len() as i64
                + payload.recurring_rules.len() as i64
                + payload.no_spend_days.len() as i64;
            // Mutex is released before blocking HTTP request so offline logging never freezes.
            let body = sync::push_sync_payload(&base_url, &token, &payload)?;
            let pulled = self
                .lock()?
                .apply_sync_response_for(&sync_uid, &payload, &body)?;
            Ok(SyncResult {
                pushed,
                pulled,
                server_seq: body.server_seq,
                synced_at: now_rfc3339(),
            })
        }

        pub fn check_latest_release(&self, base_url: String) -> Result<ReleaseInfo, SisaError> {
            sync::fetch_latest_release(&base_url)
        }

        pub fn parse_line(
            &self,
            text: String,
            today_iso: Option<String>,
        ) -> Result<ParseResult, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.parse_input_cached(&text, today)
        }

        pub fn preview_input_and_budget(
            &self,
            text: String,
            today_iso: Option<String>,
        ) -> Result<InputPreview, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.preview_input_and_budget(&text, today)
        }

        pub fn evaluate_voice(
            &self,
            candidates: Vec<String>,
            today_iso: Option<String>,
            ask_before_saving: bool,
        ) -> Result<VoiceEvalResult, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?
                .evaluate_voice_cached(&candidates, today, ask_before_saving)
        }

        pub fn home_snapshot(
            &self,
            today_iso: Option<String>,
            preview_extra: i64,
        ) -> Result<HomeSnapshot, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.home_snapshot(today, preview_extra)
        }

        /// Spending for `period`, or for the current month when it is not given.
        pub fn spending_report(
            &self,
            period: Option<Period>,
            today_iso: Option<String>,
        ) -> Result<SpendingReport, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.spending_report(period, today)
        }

        /// Months (YYYY-MM) that have entries, plus the current one, oldest first.
        pub fn months_with_entries(
            &self,
            today_iso: Option<String>,
        ) -> Result<Vec<String>, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.months_with_entries(today)
        }

        pub fn add_entry(
            &self,
            name: String,
            amount: i64,
            category_id: Option<String>,
            spent_on: Option<String>,
            source: String,
        ) -> Result<Entry, SisaError> {
            let day = spent_on.unwrap_or_else(|| jakarta_today().format("%Y-%m-%d").to_string());
            self.lock()?
                .add_entry(&name, amount, category_id, &day, &source, false)
        }

        pub fn get_entry(&self, id: String) -> Result<Entry, SisaError> {
            self.lock()?.get_entry(&id)
        }

        pub fn update_entry(
            &self,
            id: String,
            name: String,
            amount: i64,
            category_id: Option<String>,
            spent_on: String,
            learn_rule: bool,
        ) -> Result<Entry, SisaError> {
            self.lock()?
                .update_entry(&id, &name, amount, category_id, &spent_on, learn_rule)
        }

        pub fn set_entry_category(
            &self,
            id: String,
            category_id: String,
        ) -> Result<Entry, SisaError> {
            self.lock()?.set_entry_category(&id, &category_id)
        }

        pub fn delete_entry(&self, id: String) -> Result<Entry, SisaError> {
            self.lock()?.delete_entry(&id)
        }

        pub fn restore_entry(&self, id: String) -> Result<Entry, SisaError> {
            self.lock()?.restore_entry(&id)
        }

        pub fn history_by_day(
            &self,
            query: String,
            today_iso: Option<String>,
        ) -> Result<Vec<HistoryDayGroup>, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.history_by_day(&query, today)
        }

        pub fn history_by_name(&self, query: String) -> Result<Vec<HistoryNameGroup>, SisaError> {
            self.lock()?.history_by_name(&query)
        }

        pub fn history_filtered(
            &self,
            filter: EntryFilter,
            today_iso: Option<String>,
        ) -> Result<HistorySnapshot, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.history_filtered(&filter, today)
        }

        pub fn mark_nothing_spent(&self, days: Vec<String>) -> Result<(), SisaError> {
            self.lock()?.mark_no_spend(&days)
        }

        pub fn estimate_empty_days(
            &self,
            days: Vec<String>,
            today_iso: Option<String>,
        ) -> Result<i64, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.estimate_gap_days(&days, today)
        }

        pub fn get_settings(&self) -> Result<UserSettings, SisaError> {
            self.lock()?.get_user_settings()
        }

        pub fn update_settings(
            &self,
            monthly_budget: Option<i64>,
            buffer_percent: i32,
            period_start_day: i32,
            today_iso: Option<String>,
        ) -> Result<UserSettings, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?
                .update_settings(monthly_budget, buffer_percent, period_start_day, today)
        }

        pub fn list_recurring_rules(&self) -> Result<Vec<RecurringRule>, SisaError> {
            self.lock()?.list_recurring_rules()
        }

        #[allow(clippy::too_many_arguments)]
        pub fn save_recurring_rule(
            &self,
            id: Option<String>,
            name: String,
            amount: i64,
            day_of_month: i32,
            category_id: Option<String>,
            is_active: bool,
            today_iso: Option<String>,
        ) -> Result<RecurringRule, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.save_recurring_rule(
                id,
                &name,
                amount,
                day_of_month,
                category_id,
                is_active,
                today,
            )
        }

        pub fn delete_recurring_rule(
            &self,
            id: String,
            today_iso: Option<String>,
        ) -> Result<(), SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.delete_recurring_rule(&id, today)
        }

        pub fn voice_biasing_strings(&self) -> Result<Vec<String>, SisaError> {
            self.lock()?.voice_biasing_strings()
        }

        pub fn export_csv(&self) -> Result<String, SisaError> {
            self.lock()?.export_csv()
        }

        pub fn export_preview(
            &self,
            filter: EntryFilter,
            today_iso: Option<String>,
        ) -> Result<ExportPreview, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.export_preview(&filter, today)
        }

        pub fn export_xlsx(
            &self,
            filter: EntryFilter,
            sheets: ExportSheets,
            today_iso: Option<String>,
        ) -> Result<Vec<u8>, SisaError> {
            let today = parse_date_or_today(today_iso);
            self.lock()?.export_xlsx(&filter, &sheets, today)
        }

        pub fn record_input_event(
            &self,
            source: String,
            outcome: String,
            duration_ms: i64,
        ) -> Result<(), SisaError> {
            self.lock()?.record_input_event(&InputEvent {
                at: now_rfc3339(),
                source,
                outcome,
                duration_ms,
            })
        }

        pub fn input_metrics(&self) -> Result<InputMetricsSummary, SisaError> {
            self.lock()?.input_metrics()
        }
    }

    impl SisaCore {
        fn lock(&self) -> Result<std::sync::MutexGuard<'_, Store>, SisaError> {
            self.store
                .lock()
                .map_err(|_| SisaError::Storage("Store mutex poisoned".to_string()))
        }
    }
}

#[cfg(feature = "ffi")]
pub use ffi_impl::*;
