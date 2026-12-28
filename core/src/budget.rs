use std::collections::HashMap;

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, Utc};
use uuid::Uuid;

use crate::categories::{UNCATEGORIZED, category_label, is_valid_category};
use crate::models::{
    BudgetSnapshot, CategoryTotal, DayBar, Entry, NoSpendDay, PeriodSetting, RecurringRule,
    TankMood,
};
use crate::money::{floor500, format_short_plain, format_short_rp};

const JAKARTA_OFFSET_SECS: i32 = 7 * 3600;
const RECURRING_NAMESPACE: Uuid = Uuid::from_bytes([
    0x7f, 0x3b, 0x91, 0x2c, 0x4e, 0x85, 0x4a, 0x19, 0xb6, 0x0d, 0x5c, 0xe2, 0x1a, 0x98, 0x34, 0x6f,
]);

/// Current local date in Asia/Jakarta (UTC+7, no DST).
pub fn jakarta_today() -> NaiveDate {
    let tz = FixedOffset::east_opt(JAKARTA_OFFSET_SECS).unwrap();
    Utc::now().with_timezone(&tz).date_naive()
}

/// RFC 3339 UTC timestamp with millisecond precision for LWW sync comparisons.
pub fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Parse an RFC 3339 timestamp into UTC for exact chronological comparison.
pub fn parse_rfc3339_utc(ts: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Normalize an RFC 3339 timestamp to canonical UTC millisecond form (`YYYY-MM-DDTHH:MM:SS.fffZ`).
pub fn normalize_rfc3339_millis(ts: &str) -> Option<String> {
    parse_rfc3339_utc(ts).map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

/// Strict chronological LWW comparison: true iff `candidate` is strictly newer than `existing`.
pub fn is_newer_ts(candidate: &str, existing: &str) -> bool {
    match (parse_rfc3339_utc(candidate), parse_rfc3339_utc(existing)) {
        (Some(c), Some(e)) => c > e,
        (Some(_), None) => true,
        _ => false,
    }
}

/// Strict YYYY-MM-DD date validator for storage writes.
pub fn is_valid_iso_date(value: &str) -> bool {
    value.len() == 10 && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

/// Deterministic UUIDv5 for recurring entries keyed by `(user_id, rule_id, charge_month)`
/// so changing `period_start_day` can never duplicate a bill within the same calendar month.
pub fn recurring_entry_id(user_id: &str, rule_id: &str, charge_month: NaiveDate) -> String {
    let month_start = NaiveDate::from_ymd_opt(charge_month.year(), charge_month.month(), 1)
        .unwrap_or(charge_month);
    let key = format!("{user_id}:{rule_id}:{}", month_start.format("%Y-%m-%d"));
    Uuid::new_v5(&RECURRING_NAMESPACE, key.as_bytes()).to_string()
}

/// First day of the calendar month for a charge date (stable across `period_start_day` changes).
pub fn recurring_charge_month(charge_date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(charge_date.year(), charge_date.month(), 1).unwrap_or(charge_date)
}

/// Clamp `day` to the last valid calendar day of `(year, month)`.
pub fn clamp_day_in_month(year: i32, month: u32, day: u32) -> NaiveDate {
    let max_day = days_in_month(year, month);
    NaiveDate::from_ymd_opt(year, month, day.min(max_day).max(1)).unwrap()
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_y, next_m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first_next = NaiveDate::from_ymd_opt(next_y, next_m, 1).unwrap();
    (first_next - Duration::days(1)).day()
}

/// Compute `[period_start, period_end]` inclusive for `date` given `period_start_day` (1..=31).
pub fn period_bounds(date: NaiveDate, period_start_day: i32) -> (NaiveDate, NaiveDate) {
    let start_dom = period_start_day.clamp(1, 31) as u32;
    let this_month_start = clamp_day_in_month(date.year(), date.month(), start_dom);

    let period_start = if date >= this_month_start {
        this_month_start
    } else {
        let (prev_y, prev_m) = if date.month() == 1 {
            (date.year() - 1, 12)
        } else {
            (date.year(), date.month() - 1)
        };
        clamp_day_in_month(prev_y, prev_m, start_dom)
    };

    let (next_y, next_m) = if period_start.month() == 12 {
        (period_start.year() + 1, 1)
    } else {
        (period_start.year(), period_start.month() + 1)
    };
    let next_start = clamp_day_in_month(next_y, next_m, start_dom);
    let period_end = next_start - Duration::days(1);
    (period_start, period_end)
}

/// Date on which a recurring rule charges within `[period_start, period_end]`.
/// Uses `period_start_day` so each cycle maps 1-to-1 to a single calendar month even in February
/// when `period_start_day` is 29..=31.
pub fn recurring_charge_date(
    period_start: NaiveDate,
    period_end: NaiveDate,
    period_start_day: i32,
    day_of_month: i32,
) -> NaiveDate {
    let start_dom = period_start_day.clamp(1, 31);
    let dom = day_of_month.clamp(1, 31) as u32;
    let target = if day_of_month.clamp(1, 31) >= start_dom {
        clamp_day_in_month(period_start.year(), period_start.month(), dom)
    } else {
        let (next_y, next_m) = if period_start.month() == 12 {
            (period_start.year() + 1, 1)
        } else {
            (period_start.year(), period_start.month() + 1)
        };
        clamp_day_in_month(next_y, next_m, dom)
    };
    target.clamp(period_start, period_end)
}

/// True if an entry is money spent, for monthly totals and History (PRD Section 8.3).
/// Unlike `counts_as_spending` this includes fixed bills once they are charged.
pub fn counts_in_report(entry: &Entry) -> bool {
    entry.deleted_at.is_none()
        && !entry.excluded_from_stats
        && !entry.is_estimate
        && entry.category_id.as_deref() != Some("transfer")
}

/// True if an entry counts toward daily limits (PRD Section 8.1). Fixed bills are already taken off the cap.
/// Estimate placeholders are excluded so unlogged days stay honest (Rp0) unless replaced with a real expense.
pub fn counts_as_spending(entry: &Entry) -> bool {
    counts_in_report(entry) && !is_fixed_bill(entry)
}

pub fn is_fixed_bill(entry: &Entry) -> bool {
    entry.recurring_id.is_some() || entry.source == "recurring"
}

/// Category an entry is reported under; missing or unknown codes become `UNCATEGORIZED`.
pub fn report_category(entry: &Entry) -> &str {
    entry
        .category_id
        .as_deref()
        .filter(|c| is_valid_category(c))
        .unwrap_or(UNCATEGORIZED)
}

pub fn report_category_label(code: &str) -> &'static str {
    category_label(code).unwrap_or("No category")
}

/// Total of the entries that count as spending.
pub fn counted_total(entries: &[Entry]) -> i64 {
    entries
        .iter()
        .filter(|e| counts_in_report(e))
        .fold(0i64, |acc, e| acc.saturating_add(e.amount))
}

/// Point-in-time check at `period_end` so versioned rules closed before a cycle ends never
/// overlap and double-count when `period_start_day` shifts.
pub fn is_rule_effective_in_period(rule: &RecurringRule, period_end: NaiveDate) -> bool {
    let pe_s = period_end.format("%Y-%m-%d").to_string();
    rule.deleted_at.is_none()
        && rule.is_active
        && rule.effective_from <= pe_s
        && rule
            .effective_until
            .as_deref()
            .is_none_or(|end| end >= pe_s.as_str())
}

/// Compute active fixed bills sum for a period (respects `is_active`, `deleted_at`, `effective_from`, `effective_until`).
pub fn fixed_bills_total(
    _period_start: NaiveDate,
    period_end: NaiveDate,
    rules: &[RecurringRule],
) -> i64 {
    rules
        .iter()
        .filter(|r| is_rule_effective_in_period(r, period_end))
        .fold(0i64, |acc, r| acc.saturating_add(r.amount.max(0)))
}

/// Compute the budget snapshot strictly using PRD Section 8.1 formulas.
pub fn compute_budget(
    today: NaiveDate,
    setting: &PeriodSetting,
    recurring_rules: &[RecurringRule],
    entries: &[Entry],
    preview_extra: i64,
) -> BudgetSnapshot {
    let (period_start, period_end) = period_bounds(today, setting.period_start_day);
    let ps_str = period_start.format("%Y-%m-%d").to_string();
    let pe_str = period_end.format("%Y-%m-%d").to_string();
    let today_str = today.format("%Y-%m-%d").to_string();
    let period_label = period_start.format("%B").to_string();

    let fixed_bills = fixed_bills_total(period_start, period_end, recurring_rules);

    let mut spent_before_today: i64 = 0;
    let mut spent_today: i64 = preview_extra.max(0);
    let mut has_period_entries = false;

    for e in entries {
        if !counts_as_spending(e) {
            continue;
        }
        if e.spent_on >= ps_str && e.spent_on <= pe_str {
            has_period_entries = true;
            if e.spent_on < today_str {
                spent_before_today = spent_before_today.saturating_add(e.amount);
            } else if e.spent_on == today_str {
                spent_today = spent_today.saturating_add(e.amount);
            }
        }
    }

    let days_left = ((period_end - today).num_days() + 1).max(1);
    let Some(cap) = setting.monthly_budget.filter(|c| *c > 0) else {
        return BudgetSnapshot {
            today: today_str,
            period_start: ps_str,
            period_end: pe_str,
            period_label,
            has_cap: false,
            monthly_cap: 0,
            fixed_bills,
            fixed_bills_exceed_cap: false,
            buffer_percent: setting.buffer_percent,
            buffer_amount: 0,
            free: 0,
            spent_before_today,
            spent_today,
            days_left: days_left as i32,
            daily_limit: 0,
            left_today: 0,
            left_month: 0,
            tomorrow_limit: None,
            eats_into_buffer: false,
            mood: TankMood::NoCap,
            liquid_ratio: 0.0,
            month_liquid_ratio: 0.0,
            month_used_percent: 0,
            is_first_day_empty: !has_period_entries,
        };
    };

    let fixed_bills_exceed_cap = fixed_bills > cap;
    let free = cap.saturating_sub(fixed_bills);
    let buffer_percent = setting.buffer_percent.clamp(0, 20);
    let buffer_amount = if free > 0 {
        ((free as i128 * i128::from(buffer_percent)) / 100) as i64
    } else {
        0
    };
    let spendable = free.saturating_sub(buffer_amount);

    let daily_limit = floor500(spendable.saturating_sub(spent_before_today).max(0) / days_left);
    let left_today = daily_limit.saturating_sub(spent_today);
    let spent_total = spent_before_today.saturating_add(spent_today);
    let left_month = free.saturating_sub(spent_total);
    let tomorrow_limit = if days_left > 1 {
        Some(floor500(
            spendable.saturating_sub(spent_total).max(0) / (days_left - 1),
        ))
    } else {
        None
    };

    let eats_into_buffer = left_month >= 0 && spendable.saturating_sub(spent_total) < 0;

    let ratio = if daily_limit > 0 {
        (left_today as f64 / daily_limit as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mood = if left_month < 0 {
        TankMood::OverMonth
    } else if left_today < 0 || fixed_bills_exceed_cap {
        TankMood::Over
    } else if ratio < 0.3 {
        TankMood::Low
    } else {
        TankMood::Fine
    };

    let month_liquid_ratio = if free > 0 {
        (left_month as f64 / free as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let month_used_percent = if cap > 0 {
        (((cap as i128 - left_month as i128) as f64 / cap as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as i32
    } else {
        0
    };

    BudgetSnapshot {
        today: today_str,
        period_start: ps_str,
        period_end: pe_str,
        period_label,
        has_cap: true,
        monthly_cap: cap,
        fixed_bills,
        fixed_bills_exceed_cap,
        buffer_percent,
        buffer_amount,
        free,
        spent_before_today,
        spent_today,
        days_left: days_left as i32,
        daily_limit,
        left_today,
        left_month,
        tomorrow_limit,
        eats_into_buffer,
        mood,
        liquid_ratio: if matches!(mood, TankMood::Over | TankMood::OverMonth) {
            0.0
        } else {
            ratio
        },
        month_liquid_ratio,
        month_used_percent,
        is_first_day_empty: !has_period_entries,
    }
}

/// Detect empty days in the current period strictly before `today` (PRD Section 8.4).
pub fn find_gap_days(
    today: NaiveDate,
    period_start: NaiveDate,
    entries: &[Entry],
    no_spend_days: &[NoSpendDay],
) -> Vec<String> {
    let mut active_days: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for e in entries {
        if counts_as_spending(e) || (e.is_estimate && e.deleted_at.is_none()) {
            active_days.insert(e.spent_on.as_str());
        }
    }
    for d in no_spend_days {
        if d.deleted_at.is_none() {
            active_days.insert(d.day.as_str());
        }
    }

    // Only flag empty days if the user has at least one filled day in the period (so a fresh month isn't noisy).
    let ps_str = period_start.format("%Y-%m-%d").to_string();
    let today_str = today.format("%Y-%m-%d").to_string();
    let has_any_earlier_entry = active_days
        .iter()
        .any(|d| *d >= ps_str.as_str() && *d < today_str.as_str());
    if !has_any_earlier_entry {
        return Vec::new();
    }

    let mut gaps = Vec::new();
    let mut cursor = period_start;
    while cursor < today {
        let key = cursor.format("%Y-%m-%d").to_string();
        if !active_days.contains(key.as_str()) {
            gaps.push(key);
        }
        cursor += Duration::days(1);
    }
    gaps
}

/// Estimate daily spend for gap days: average of last 14 filled days excluding single entries >= 10% of cap, floored to Rp500 (PRD 8.4).
pub fn compute_gap_estimate(
    today: NaiveDate,
    monthly_cap: Option<i64>,
    entries: &[Entry],
    no_spend_days: &[NoSpendDay],
) -> i64 {
    let outlier_threshold = monthly_cap.filter(|c| *c > 0).map(|c| c / 10);
    let mut daily_totals: HashMap<&str, i64> = HashMap::new();
    let today_str = today.format("%Y-%m-%d").to_string();

    for e in entries {
        if !counts_as_spending(e) || e.spent_on >= today_str {
            continue;
        }
        if let Some(limit) = outlier_threshold
            && e.amount >= limit
        {
            continue;
        }
        let slot = daily_totals.entry(e.spent_on.as_str()).or_insert(0);
        *slot = slot.saturating_add(e.amount);
    }

    for d in no_spend_days {
        if d.deleted_at.is_none() && d.day < today_str {
            daily_totals.entry(d.day.as_str()).or_insert(0);
        }
    }

    if daily_totals.is_empty() {
        return 0;
    }

    let mut filled_dates: Vec<(&str, i64)> = daily_totals.into_iter().collect();
    filled_dates.sort_by(|a, b| b.0.cmp(a.0));
    filled_dates.truncate(14);

    let sum: i64 = filled_dates
        .iter()
        .fold(0i64, |acc, (_, v)| acc.saturating_add(*v));
    floor500(sum / filled_dates.len() as i64)
}

/// Build the 7-day chart bars ending on `today` using a single O(D) prefix-sum pass (PRD Section 7.5).
pub fn build_week_bars(
    today: NaiveDate,
    setting: &PeriodSetting,
    current: &BudgetSnapshot,
    entries: &[Entry],
    gap_days: &[String],
) -> (Vec<DayBar>, i64, f64) {
    let (period_start, period_end) = period_bounds(today, setting.period_start_day);
    let spendable = current.free.saturating_sub(current.buffer_amount);
    let earliest_bar = today - Duration::days(6);

    let mut day_totals: HashMap<NaiveDate, i64> = HashMap::new();
    for e in entries {
        if !counts_as_spending(e) {
            continue;
        }
        if let Ok(d) = NaiveDate::parse_from_str(&e.spent_on, "%Y-%m-%d")
            && ((d >= period_start && d <= period_end) || (d >= earliest_bar && d <= today))
        {
            let slot = day_totals.entry(d).or_insert(0);
            *slot = slot.saturating_add(e.amount);
        }
    }

    // Single O(D) prefix sum of spending strictly before each day in [period_start, period_end].
    let total_period_days = ((period_end - period_start).num_days() + 1).max(0) as usize;
    let mut prefix_before = Vec::with_capacity(total_period_days);
    let mut running = 0i64;
    let mut cursor = period_start;
    while cursor <= period_end {
        prefix_before.push(running);
        running = running.saturating_add(*day_totals.get(&cursor).unwrap_or(&0));
        cursor += Duration::days(1);
    }

    let gap_set: std::collections::HashSet<&str> = gap_days.iter().map(String::as_str).collect();
    let mut raw_bars = Vec::with_capacity(7);
    let mut max_val = current.daily_limit.max(1);

    for offset in (0..7).rev() {
        let day = today - Duration::days(offset);
        let key = day.format("%Y-%m-%d").to_string();
        let spent = *day_totals.get(&day).unwrap_or(&0);
        let limit = if current.has_cap && day >= period_start && day <= period_end {
            let idx = (day - period_start).num_days() as usize;
            let before = prefix_before.get(idx).copied().unwrap_or(0);
            let days_rem = ((period_end - day).num_days() + 1).max(1);
            floor500(spendable.saturating_sub(before).max(0) / days_rem)
        } else {
            current.daily_limit
        };
        max_val = max_val.max(spent).max(limit);
        raw_bars.push((day, key, spent, limit));
    }

    // Outlier cap at 2.5 * today's limit (PRD Section 7.5).
    let cap_top = if current.daily_limit > 0 {
        ((current.daily_limit as f64) * 2.5).round() as i64
    } else {
        i64::MAX
    };
    let chart_top = max_val.min(cap_top).max(1);
    let limit_ratio = if current.daily_limit > 0 {
        (current.daily_limit as f64 / chart_top as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let bars = raw_bars
        .into_iter()
        .map(|(day, key, spent, limit)| {
            let is_today = day == today;
            let is_missing = gap_set.contains(key.as_str());
            let is_over = current.has_cap && limit > 0 && spent > limit && !is_missing;
            let is_low = is_today
                && current.has_cap
                && limit > 0
                && !is_over
                && spent > ((limit as i128 * 7) / 10) as i64;
            let is_capped = current.daily_limit > 0 && spent > cap_top && !is_missing;
            DayBar {
                date: key,
                day_label: if is_today {
                    "Today".to_string()
                } else {
                    day.format("%a").to_string()
                },
                spent,
                limit,
                is_today,
                is_missing,
                is_over,
                is_low,
                is_capped,
                value_label: format_short_plain(spent),
            }
        })
        .collect();

    (bars, chart_top, limit_ratio)
}

/// Build the "Where it went" rows: every category with spending, largest first (PRD 7.5).
pub fn build_category_breakdown(entries: &[Entry]) -> Vec<CategoryTotal> {
    let mut totals: HashMap<&str, i64> = HashMap::new();
    for e in entries.iter().filter(|e| counts_in_report(e)) {
        let slot = totals.entry(report_category(e)).or_insert(0);
        *slot = slot.saturating_add(e.amount);
    }
    let mut out: Vec<CategoryTotal> = totals
        .into_iter()
        .map(|(code, amount)| CategoryTotal {
            category_id: code.to_string(),
            label: report_category_label(code).to_string(),
            amount,
            amount_short: format_short_rp(amount),
        })
        .collect();
    out.sort_by(|a, b| {
        b.amount
            .cmp(&a.amount)
            .then_with(|| a.category_id.cmp(&b.category_id))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_entry(id: &str, name: &str, amount: i64, spent_on: &str, cat: Option<&str>) -> Entry {
        Entry {
            id: id.to_string(),
            user_id: "andi".to_string(),
            name: name.to_string(),
            amount,
            category_id: cat.map(str::to_string),
            spent_on: spent_on.to_string(),
            recurring_id: None,
            is_estimate: false,
            source: "text".to_string(),
            created_at: "2026-12-17T00:00:00Z".to_string(),
            updated_at: "2026-12-17T00:00:00Z".to_string(),
            deleted_at: None,
            excluded_from_stats: false,
        }
    }

    fn mk_rule(id: &str, amount: i64, day: i32) -> RecurringRule {
        RecurringRule {
            id: id.to_string(),
            user_id: "andi".to_string(),
            name: "Fixed".to_string(),
            amount,
            day_of_month: day,
            category_id: Some("bills".to_string()),
            is_active: true,
            effective_from: "2026-12-01".to_string(),
            effective_until: None,
            updated_at: "2026-12-01T00:00:00Z".to_string(),
            deleted_at: None,
        }
    }

    #[test]
    fn matches_prd_section_8_2_worked_example_exactly() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let setting = PeriodSetting {
            user_id: "andi".to_string(),
            period_start: "2026-12-01".to_string(),
            monthly_budget: Some(2_500_000),
            buffer_percent: 10,
            period_start_day: 1,
            updated_at: "2026-12-01T00:00:00Z".to_string(),
        };
        let rules = vec![mk_rule("kos", 900_000, 1)];
        let entries = vec![
            mk_entry("1", "Earlier", 850_000, "2026-12-10", Some("meal")),
            mk_entry("2", "Today", 11_000, "2026-12-17", Some("coffee")),
            // Transfer and excluded must NOT count.
            mk_entry("3", "Tarik tunai", 500_000, "2026-12-11", Some("transfer")),
        ];

        let now = compute_budget(today, &setting, &rules, &entries, 0);
        assert_eq!(now.free, 1_600_000);
        assert_eq!(now.buffer_amount, 160_000);
        assert_eq!(now.days_left, 15);
        assert_eq!(now.daily_limit, 39_000);
        assert_eq!(now.left_today, 28_000);
        assert_eq!(now.left_month, 739_000);
        assert_eq!(now.mood, TankMood::Fine);

        let after_shoes = compute_budget(today, &setting, &rules, &entries, 250_000);
        assert_eq!(after_shoes.left_today, -222_000);
        assert_eq!(after_shoes.tomorrow_limit, Some(23_500));
        assert_eq!(after_shoes.mood, TankMood::Over);
    }

    #[test]
    fn first_and_last_day_and_start_days_29_to_31() {
        let setting = PeriodSetting {
            user_id: "andi".to_string(),
            period_start: "2026-12-01".to_string(),
            monthly_budget: Some(3_100_000),
            buffer_percent: 0,
            period_start_day: 1,
            updated_at: "2026-12-01T00:00:00Z".to_string(),
        };
        let first = compute_budget(
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            &setting,
            &[],
            &[],
            0,
        );
        assert_eq!(first.days_left, 31);
        assert_eq!(first.daily_limit, 100_000);
        assert_eq!(first.tomorrow_limit, Some(103_000)); // floor500(3_100_000 / 30)

        let last = compute_budget(
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            &setting,
            &[],
            &[],
            0,
        );
        assert_eq!(last.days_left, 1);
        assert_eq!(last.tomorrow_limit, None);

        // Start day 31 clamps cleanly in February (non-leap 2026 -> Feb 28).
        let (ps, pe) = period_bounds(NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(), 31);
        assert_eq!(ps, NaiveDate::from_ymd_opt(2026, 1, 31).unwrap());
        assert_eq!(pe, NaiveDate::from_ymd_opt(2026, 2, 27).unwrap());

        let (ps2, pe2) = period_bounds(NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(), 31);
        assert_eq!(ps2, NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
        assert_eq!(pe2, NaiveDate::from_ymd_opt(2026, 3, 30).unwrap());

        // Recurring entry UUID is deterministic.
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(
            recurring_entry_id("andi", "kos", d),
            recurring_entry_id("andi", "kos", d)
        );
        assert_ne!(
            recurring_entry_id("andi", "kos", d),
            recurring_entry_id("andi", "kos", NaiveDate::from_ymd_opt(2026, 11, 1).unwrap())
        );
    }

    #[test]
    fn gap_estimate_excludes_outliers_over_10_percent() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let entries = vec![
            mk_entry("1", "Makan", 30_000, "2026-12-10", Some("meal")),
            mk_entry("2", "Laptop", 500_000, "2026-12-11", Some("shopping")), // >= 10% of 2.5M
            mk_entry("3", "Kopi", 20_000, "2026-12-12", Some("coffee")),
        ];
        // Filled non-outlier days: Dec 10 (30k), Dec 12 (20k) -> avg 25k.
        assert_eq!(
            compute_gap_estimate(today, Some(2_500_000), &entries, &[]),
            25_000
        );
    }

    #[test]
    fn no_spend_today_raises_tomorrow_limit_and_estimate_ignored() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let setting = PeriodSetting {
            user_id: "andi".to_string(),
            period_start: "2026-12-01".to_string(),
            monthly_budget: Some(1_000_000),
            buffer_percent: 20,
            period_start_day: 1,
            updated_at: "2026-12-01T00:00:00Z".to_string(),
        };
        let mut fake_est = mk_entry("est-1", "Estimated day", 198_000, "2026-12-01", None);
        fake_est.is_estimate = true;
        fake_est.source = "gap".to_string();

        // With no real spending today, tomorrow's daily limit rises (same money across fewer days).
        let snap = compute_budget(today, &setting, &[], &[fake_est], 0);
        assert_eq!(snap.spent_today, 0);
        assert_eq!(snap.daily_limit, 25_500);
        assert_eq!(snap.tomorrow_limit, Some(26_500));
        assert!(snap.tomorrow_limit.unwrap() > snap.daily_limit);
        assert_eq!(snap.left_month, 1_000_000);
    }

    #[test]
    fn fixed_bills_exceed_cap_and_over_month_mood() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let setting = PeriodSetting {
            user_id: "u".to_string(),
            period_start: "2026-12-01".to_string(),
            monthly_budget: Some(500_000),
            buffer_percent: 10,
            period_start_day: 1,
            updated_at: "2026-12-01T00:00:00Z".to_string(),
        };
        let rules = vec![mk_rule("kos", 800_000, 1)];
        let snap = compute_budget(today, &setting, &rules, &[], 0);
        assert!(snap.fixed_bills_exceed_cap);
        assert_eq!(snap.mood, TankMood::OverMonth);
    }

    #[test]
    fn lww_timestamp_comparison_handles_millis_and_offsets() {
        // ASCII '.' (46) < 'Z' (90), so naive string compare would wrongly say whole-second > millis.
        assert!(is_newer_ts(
            "2026-12-27T12:00:00.999Z",
            "2026-12-27T12:00:00Z"
        ));
        assert!(!is_newer_ts(
            "2026-12-27T12:00:00Z",
            "2026-12-27T12:00:00.001Z"
        ));
        assert!(!is_newer_ts(
            "2026-12-27T12:00:00.000Z",
            "2026-12-27T12:00:00Z"
        ));
        // Offset comparison: 19:00+07:00 == 12:00Z.
        assert!(is_newer_ts(
            "2026-12-27T19:00:01+07:00",
            "2026-12-27T12:00:00.500Z"
        ));
        assert!(is_valid_iso_date("2026-12-27"));
        assert!(!is_valid_iso_date("2026-13-01"));
        assert!(!is_valid_iso_date("not-a-date"));
        // Malformed candidate must never beat a valid RFC 3339 timestamp.
        assert!(!is_newer_ts("Z", "2026-12-27T12:00:00.000Z"));
        // End-of-month gap charges at period_end, not nearly a month early at period_start.
        let (ps, pe) = period_bounds(NaiveDate::from_ymd_opt(2026, 2, 10).unwrap(), 31);
        assert_eq!(
            recurring_charge_date(ps, pe, 31, 28),
            NaiveDate::from_ymd_opt(2026, 2, 27).unwrap()
        );
    }

    #[test]
    fn recurring_charge_date_maps_cycles_one_to_one_with_calendar_months() {
        for year in [2027, 2028] {
            for start_day in 1..=31 {
                for dom in 1..=31 {
                    let mut seen_months = std::collections::HashSet::new();
                    for month in 1..=12 {
                        let ps = clamp_day_in_month(year, month, start_day as u32);
                        let (bounded_ps, bounded_pe) = period_bounds(ps, start_day);
                        assert_eq!(bounded_ps, ps);
                        let charge = recurring_charge_date(bounded_ps, bounded_pe, start_day, dom);
                        assert!(
                            charge >= bounded_ps && charge <= bounded_pe,
                            "out of bounds y={year} m={month} start={start_day} dom={dom} charge={charge} [{bounded_ps}..{bounded_pe}]"
                        );
                        let key = recurring_charge_month(charge);
                        assert!(
                            seen_months.insert(key),
                            "duplicate charge month y={year} m={month} start={start_day} dom={dom} key={key}"
                        );
                    }
                    assert_eq!(seen_months.len(), 12);
                }
            }
        }
    }

    #[test]
    fn fixed_bills_total_does_not_double_count_shifted_rule_versions() {
        let mut old = mk_rule("v1", 750_000, 28);
        old.effective_from = "2026-12-01".to_string();
        old.effective_until = Some("2026-12-24".to_string());
        let mut new = mk_rule("v2", 800_000, 28);
        new.effective_from = "2026-12-25".to_string();
        let (ps, pe) = period_bounds(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(), 1);
        assert_eq!(fixed_bills_total(ps, pe, &[old, new]), 800_000);
    }
}
