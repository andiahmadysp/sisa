use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct CategoryInfo {
    pub id: String,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct CategoryRule {
    pub user_id: String,
    pub keyword: String,
    pub category_id: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Entry {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub amount: i64,
    pub category_id: Option<String>,
    pub spent_on: String, // YYYY-MM-DD in Asia/Jakarta
    pub recurring_id: Option<String>,
    pub is_estimate: bool,
    pub source: String, // text | voice | repeat | recurring | gap | import
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub excluded_from_stats: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct RecurringRule {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub amount: i64,
    pub day_of_month: i32,
    pub category_id: Option<String>,
    pub is_active: bool,
    pub effective_from: String, // YYYY-MM-DD period start when rule applies
    #[serde(default)]
    pub effective_until: Option<String>, // YYYY-MM-DD inclusive last day rule applies
    pub updated_at: String,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct NoSpendDay {
    pub user_id: String,
    pub day: String, // YYYY-MM-DD
    pub updated_at: String,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PeriodSetting {
    pub user_id: String,
    pub period_start: String, // YYYY-MM-DD
    pub monthly_budget: Option<i64>,
    pub buffer_percent: i32,
    pub period_start_day: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct UserSettings {
    pub user_id: String,
    pub username: String,
    pub monthly_budget: Option<i64>,
    pub period_start_day: i32,
    pub buffer_percent: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct InputEvent {
    pub at: String,
    pub source: String,  // voice | text | repeat
    pub outcome: String, // saved | undo | edit | failed | cancelled | review
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct RepeatChip {
    pub name: String,
    pub amount: i64,
    pub category_id: Option<String>,
    pub label: String,
    pub count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ParsedItem {
    pub raw_segment: String,
    pub name: String,
    pub amount: i64,
    pub category_id: Option<String>,
    pub category_label: Option<String>,
    pub spent_on: String, // YYYY-MM-DD
    pub needs_check: bool,
    pub check_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ParseResult {
    pub items: Vec<ParsedItem>,
    pub has_any_amount: bool,
    pub is_ambiguous: bool,
    pub is_unrecognized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct VoiceEvalResult {
    pub auto_save: bool,
    pub reason: String, // auto_save | confirm_enabled | no_amount | multiple_items | above_limit | ambiguous
    pub normalized_text: String,
    pub parsed: ParseResult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum TankMood {
    Fine,
    Low,
    Over,
    OverMonth,
    NoCap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct DayBar {
    pub date: String,
    pub day_label: String, // Fri, Sat, ..., Today
    pub spent: i64,
    pub limit: i64,
    pub is_today: bool,
    pub is_missing: bool,
    pub is_over: bool,
    pub is_low: bool,
    pub is_capped: bool, // > 2.5 * today limit
    pub value_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct CategoryTotal {
    pub category_id: String, // bills | meal | ... | uncategorized
    pub label: String,
    pub amount: i64,
    pub amount_short: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct BudgetSnapshot {
    pub today: String,
    pub period_start: String,
    pub period_end: String,
    pub period_label: String, // e.g. "December"
    pub has_cap: bool,
    pub monthly_cap: i64,
    pub fixed_bills: i64,
    pub fixed_bills_exceed_cap: bool,
    pub buffer_percent: i32,
    pub buffer_amount: i64,
    pub free: i64,
    pub spent_before_today: i64,
    pub spent_today: i64,
    pub days_left: i32,
    pub daily_limit: i64,
    pub left_today: i64,
    pub left_month: i64,
    pub tomorrow_limit: Option<i64>,
    pub eats_into_buffer: bool,
    pub mood: TankMood,
    pub liquid_ratio: f64,
    pub month_liquid_ratio: f64,
    pub month_used_percent: i32,
    pub is_first_day_empty: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct InputPreview {
    pub parsed: ParseResult,
    pub budget: BudgetSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HomeSnapshot {
    pub budget: BudgetSnapshot,
    pub gap_days: Vec<String>,
    pub gap_estimate: i64,
    pub week_bars: Vec<DayBar>,
    pub chart_top: i64,
    pub limit_ratio: f64,
    pub repeat_chips: Vec<RepeatChip>,
    pub has_entries: bool,
    pub pending_sync_count: i64,
    pub last_synced_at: Option<String>,
}

/// Months win over dates. All empty means all time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Period {
    pub months: Vec<String>, // YYYY-MM, named after the month the period starts in
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct EntryFilter {
    pub query: String,
    pub period: Period,
    pub category_ids: Vec<String>, // empty = every category
    pub min_amount: Option<i64>,
    pub max_amount: Option<i64>,
    pub skip_fixed_bills: bool,
    pub skip_uncounted: bool, // transfers, estimated days and imports marked as excluded
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SpendingReport {
    pub period: Period,
    pub title: String, // "December", "Oct – Dec", "2026"
    pub label: String, // "Spent this month"
    pub total_spent: i64,
    pub category_breakdown: Vec<CategoryTotal>,
}

/// Sheets added after Summary and Entries, which every export has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ExportSheets {
    pub by_category: bool,
    pub by_month: bool,
    pub by_name: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ExportPreview {
    pub title: String,
    pub entry_count: i64,
    pub total_spent: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HistoryDayGroup {
    pub date: String,
    pub label: String,
    pub total: i64,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HistoryNameGroup {
    pub name: String,
    pub category_id: Option<String>,
    pub count: i32,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HistorySnapshot {
    pub day_groups: Vec<HistoryDayGroup>,
    pub name_groups: Vec<HistoryNameGroup>,
    pub total_spent: i64,
    pub entry_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct AuthSession {
    pub user_id: String,
    pub username: String,
    pub token: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SyncPayload {
    pub since_seq: i64,
    pub settings: Option<UserSettings>,
    pub period_settings: Vec<PeriodSetting>,
    pub category_rules: Vec<CategoryRule>,
    pub entries: Vec<Entry>,
    pub recurring_rules: Vec<RecurringRule>,
    pub no_spend_days: Vec<NoSpendDay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SyncResponse {
    pub server_seq: i64,
    pub settings: Option<UserSettings>,
    pub period_settings: Vec<PeriodSetting>,
    pub category_rules: Vec<CategoryRule>,
    pub entries: Vec<Entry>,
    pub recurring_rules: Vec<RecurringRule>,
    pub no_spend_days: Vec<NoSpendDay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SyncResult {
    pub pushed: i64,
    pub pulled: i64,
    pub server_seq: i64,
    pub synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ReleaseInfo {
    pub version: String,
    pub version_code: i64,
    pub download_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct InputMetricsSummary {
    pub total_events: i64,
    pub voice_attempts: i64,
    pub voice_saved: i64,
    pub voice_undone_or_edited: i64,
    pub median_duration_ms: i64,
}
