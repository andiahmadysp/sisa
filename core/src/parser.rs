use chrono::{Duration, NaiveDate};

use crate::categories::{UserRuleMatcher, categorize_with_matcher, category_label};
use crate::models::{CategoryRule, ParseResult, ParsedItem, VoiceEvalResult};
use crate::money::VOICE_AUTO_SAVE_LIMIT;

const RELATIVE_TODAY_WORDS: &[&str] = &["hari ini", "barusan", "tadi"];
const RELATIVE_YESTERDAY_WORDS: &[&str] = &["kemarin", "kmrn", "semalam"];
const RELATIVE_TWO_DAYS_WORDS: &[&str] = &["kemarin lusa"];

/// Parse one or more expenses from Indonesian/short typed or spoken input (PRD Section 5.7).
pub fn parse_input(input: &str, today: NaiveDate, user_rules: &[CategoryRule]) -> ParseResult {
    let matcher = UserRuleMatcher::from_rules(user_rules);
    parse_input_with_matcher(input, today, &matcher)
}

const MAX_INPUT_CHARS: usize = 512;

/// Parse using a precomputed `UserRuleMatcher` (avoids rebuilding rule map on every keystroke).
pub fn parse_input_with_matcher(
    input: &str,
    today: NaiveDate,
    matcher: &UserRuleMatcher,
) -> ParseResult {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_INPUT_CHARS {
        return ParseResult {
            items: Vec::new(),
            has_any_amount: false,
            is_ambiguous: false,
            is_unrecognized: false,
        };
    }

    let segments = split_into_segments(trimmed);
    let mut items = Vec::new();
    let mut any_ambiguous = false;

    for raw_seg in segments {
        let parsed = parse_single_segment(&raw_seg, today, matcher);
        if parsed.is_ambiguous {
            any_ambiguous = true;
        }
        if let Some(item) = parsed.item {
            items.push(item);
        }
    }

    let has_any_amount = !items.is_empty();
    ParseResult {
        items,
        has_any_amount,
        is_ambiguous: any_ambiguous,
        is_unrecognized: !has_any_amount,
    }
}

/// Evaluate recognized voice results (top-3 candidates) under PRD Section 5.5 rules.
pub fn evaluate_voice_candidates(
    candidates: &[String],
    today: NaiveDate,
    user_rules: &[CategoryRule],
    ask_before_saving: bool,
) -> VoiceEvalResult {
    let matcher = UserRuleMatcher::from_rules(user_rules);
    evaluate_voice_candidates_with_matcher(candidates, today, &matcher, ask_before_saving)
}

pub fn evaluate_voice_candidates_with_matcher(
    candidates: &[String],
    today: NaiveDate,
    matcher: &UserRuleMatcher,
    ask_before_saving: bool,
) -> VoiceEvalResult {
    let mut chosen_text = String::new();
    let mut chosen_parse = ParseResult {
        items: Vec::new(),
        has_any_amount: false,
        is_ambiguous: false,
        is_unrecognized: true,
    };

    for candidate in candidates.iter().take(3) {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = parse_input_with_matcher(trimmed, today, matcher);
        if parsed.has_any_amount {
            chosen_text = trimmed.to_string();
            chosen_parse = parsed;
            break;
        }
        if chosen_text.is_empty() {
            chosen_text = trimmed.to_string();
            chosen_parse = parsed;
        }
    }

    if !chosen_parse.has_any_amount {
        return VoiceEvalResult {
            auto_save: false,
            reason: "no_amount".to_string(),
            normalized_text: chosen_text,
            parsed: chosen_parse,
        };
    }
    if ask_before_saving {
        return VoiceEvalResult {
            auto_save: false,
            reason: "confirm_enabled".to_string(),
            normalized_text: chosen_text,
            parsed: chosen_parse,
        };
    }
    if chosen_parse.items.len() != 1 {
        return VoiceEvalResult {
            auto_save: false,
            reason: "multiple_items".to_string(),
            normalized_text: chosen_text,
            parsed: chosen_parse,
        };
    }
    if chosen_parse.is_ambiguous || chosen_parse.items[0].needs_check {
        let reason = if chosen_parse.items[0].amount > VOICE_AUTO_SAVE_LIMIT {
            "above_limit"
        } else {
            "ambiguous"
        };
        return VoiceEvalResult {
            auto_save: false,
            reason: reason.to_string(),
            normalized_text: chosen_text,
            parsed: chosen_parse,
        };
    }

    VoiceEvalResult {
        auto_save: true,
        reason: "auto_save".to_string(),
        normalized_text: chosen_text,
        parsed: chosen_parse,
    }
}

/// Split on `,`, `sama`, `terus`, or `dan` ONLY when both sides contain an amount (PRD 5.7 rule 4).
fn split_into_segments(input: &str) -> Vec<String> {
    // First split on `,` that is NOT inside a number like `29,000` or `1,5jt`.
    let comma_parts = split_on_separator_commas(input);
    let mut after_commas = merge_parts_without_amounts(comma_parts, ", ");

    // Then split each piece on conjunction words when both sides contain an amount.
    let mut final_segments = Vec::new();
    for part in after_commas.drain(..) {
        let subs = split_on_conjunctions(&part);
        final_segments.extend(subs);
    }
    final_segments
}

fn split_on_separator_commas(input: &str) -> Vec<String> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    for (idx, b) in bytes.iter().enumerate() {
        if *b == b',' {
            let prev_digit = idx > 0 && bytes[idx - 1].is_ascii_digit();
            let next_digit = idx + 1 < bytes.len() && bytes[idx + 1].is_ascii_digit();
            if !(prev_digit && next_digit) {
                let piece = input[start..idx].trim();
                if !piece.is_empty() {
                    parts.push(piece.to_string());
                }
                start = idx + 1;
            }
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn split_on_conjunctions(input: &str) -> Vec<String> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.len() < 3 {
        return vec![input.trim().to_string()];
    }

    let mut result = Vec::new();
    let mut seg_start = 0usize;

    let mut i = 1usize;
    while i + 1 < tokens.len() {
        let is_conj = tokens[i].eq_ignore_ascii_case("sama")
            || tokens[i].eq_ignore_ascii_case("terus")
            || tokens[i].eq_ignore_ascii_case("dan");
        if is_conj
            && has_amount_tokens(&tokens[seg_start..i])
            && has_amount_tokens(&tokens[i + 1..])
        {
            result.push(tokens[seg_start..i].join(" "));
            seg_start = i + 1;
        }
        i += 1;
    }

    let last = tokens[seg_start..].join(" ");
    if !last.is_empty() {
        result.push(last);
    }
    result
}

fn merge_parts_without_amounts(parts: Vec<String>, joiner: &str) -> Vec<String> {
    if parts.len() <= 1 {
        return parts;
    }
    let mut merged: Vec<String> = Vec::new();
    for part in parts {
        if let Some(prev) = merged.last_mut()
            && (!has_amount(prev) || !has_amount(&part))
        {
            prev.push_str(joiner);
            prev.push_str(&part);
            continue;
        }
        merged.push(part);
    }
    merged
}

fn has_amount(segment: &str) -> bool {
    let tokens: Vec<&str> = segment.split_whitespace().collect();
    has_amount_tokens(&tokens)
}

fn has_amount_tokens(tokens: &[&str]) -> bool {
    let mut i = 0usize;
    while i < tokens.len() {
        if let Some((amount, _)) = parse_numeric_span(tokens, i)
            && amount > 0
        {
            return true;
        }
        let clean = strip_edge_punct(tokens[i])
            .trim_end_matches(['.', ','])
            .to_lowercase();
        if slang_amount(&clean).is_some() {
            return true;
        }
        if is_spoken_number_token(&clean) {
            if let Some((amount, _, _)) = parse_spoken_span(tokens, i)
                && amount > 0
            {
                return true;
            }
            while i < tokens.len()
                && is_spoken_number_token(
                    &strip_edge_punct(tokens[i])
                        .trim_end_matches(['.', ','])
                        .to_lowercase(),
                )
            {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    false
}

struct SegmentParse {
    item: Option<ParsedItem>,
    is_ambiguous: bool,
}

#[derive(Debug, Clone)]
struct AmountCandidate {
    token_start: usize,
    token_end: usize, // exclusive
    amount: i64,
    ambiguous: bool,
}

fn parse_single_segment(
    raw_seg: &str,
    today: NaiveDate,
    matcher: &UserRuleMatcher,
) -> SegmentParse {
    let tokens: Vec<&str> = raw_seg.split_whitespace().collect();
    if tokens.is_empty() {
        return SegmentParse {
            item: None,
            is_ambiguous: false,
        };
    }

    // Extract relative date word if present.
    let (spent_on, date_used) = extract_relative_date(&tokens, today);

    let active_tokens: Vec<&str> = tokens
        .iter()
        .enumerate()
        .filter_map(|(i, t)| if date_used[i] { None } else { Some(*t) })
        .collect();

    let candidates = find_amount_candidates_tokens(&active_tokens);

    // PRD 5.7 rule 3: when there are several numbers in one item, the last one is the amount.
    let Some(chosen) = candidates.last().cloned() else {
        return SegmentParse {
            item: None,
            is_ambiguous: false,
        };
    };

    // Build item name by removing only the chosen amount span.
    let mut name_parts = Vec::new();
    for (idx, tok) in active_tokens.iter().enumerate() {
        if idx >= chosen.token_start && idx < chosen.token_end {
            continue;
        }
        let cleaned = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ':'));
        if !cleaned.is_empty() {
            name_parts.push(cleaned);
        }
    }

    let raw_name = name_parts.join(" ");
    let raw_name = raw_name.trim();
    let name = if raw_name.is_empty() {
        "Expense".to_string()
    } else {
        capitalize_first(raw_name)
    };

    let cat_id = if raw_name.is_empty() {
        None
    } else {
        categorize_with_matcher(raw_name, matcher)
    };
    let cat_label = cat_id
        .as_deref()
        .and_then(category_label)
        .map(str::to_string);

    let above_limit = chosen.amount > VOICE_AUTO_SAVE_LIMIT;
    let needs_check = chosen.ambiguous || above_limit;
    let check_reason = if chosen.ambiguous || above_limit {
        Some("Check amount".to_string())
    } else {
        None
    };

    SegmentParse {
        item: Some(ParsedItem {
            raw_segment: raw_seg.to_string(),
            name,
            amount: chosen.amount,
            category_id: cat_id,
            category_label: cat_label,
            spent_on: spent_on.format("%Y-%m-%d").to_string(),
            needs_check,
            check_reason,
        }),
        is_ambiguous: chosen.ambiguous,
    }
}

fn extract_relative_date(tokens: &[&str], today: NaiveDate) -> (NaiveDate, Vec<bool>) {
    let lowers: Vec<String> = tokens
        .iter()
        .map(|t| {
            t.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .collect();
    let mut used = vec![false; tokens.len()];

    for phrase in RELATIVE_TWO_DAYS_WORDS {
        let parts: Vec<&str> = phrase.split(' ').collect();
        if let Some(pos) = find_subslice(&lowers, &parts) {
            for u in &mut used[pos..pos + parts.len()] {
                *u = true;
            }
            return (today - Duration::days(2), used);
        }
    }
    for phrase in RELATIVE_YESTERDAY_WORDS {
        let parts: Vec<&str> = phrase.split(' ').collect();
        if let Some(pos) = find_subslice(&lowers, &parts) {
            for u in &mut used[pos..pos + parts.len()] {
                *u = true;
            }
            return (today - Duration::days(1), used);
        }
    }
    for phrase in RELATIVE_TODAY_WORDS {
        let parts: Vec<&str> = phrase.split(' ').collect();
        if let Some(pos) = find_subslice(&lowers, &parts) {
            for u in &mut used[pos..pos + parts.len()] {
                *u = true;
            }
            return (today, used);
        }
    }
    (today, used)
}

fn find_subslice(haystack: &[String], needle: &[&str]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&start| {
        needle
            .iter()
            .enumerate()
            .all(|(i, n)| haystack[start + i] == *n)
    })
}

fn find_amount_candidates_tokens(tokens: &[&str]) -> Vec<AmountCandidate> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        // 1. Numeric token (possibly followed by unit token like "ribu", "rb", "k", "jt", "juta").
        if let Some((amount, consumed)) = parse_numeric_span(tokens, i)
            && amount > 0
        {
            out.push(AmountCandidate {
                token_start: i,
                token_end: i + consumed,
                amount,
                ambiguous: false,
            });
            i += consumed;
            continue;
        }

        // 2. Indonesian slang words (goceng, ceban, gocap, ...).
        let clean = strip_edge_punct(tokens[i])
            .trim_end_matches(['.', ','])
            .to_lowercase();
        if let Some(slang_val) = slang_amount(&clean) {
            out.push(AmountCandidate {
                token_start: i,
                token_end: i + 1,
                amount: slang_val,
                ambiguous: false,
            });
            i += 1;
            continue;
        }

        // 3. Spoken Indonesian numbers (e.g. "satu juta lima ratus ribu", "sepuluh ribu", "dua lima").
        if is_spoken_number_token(&clean) {
            if let Some((amount, consumed, ambiguous)) = parse_spoken_span(tokens, i)
                && amount > 0
            {
                out.push(AmountCandidate {
                    token_start: i,
                    token_end: i + consumed,
                    amount,
                    ambiguous,
                });
                i += consumed;
                continue;
            }
            // Skip the entire contiguous spoken-number run on rejection so we never misparse its tail
            // (and prevent O(N^2) rescanning on long malformed runs).
            while i < tokens.len()
                && is_spoken_number_token(
                    &strip_edge_punct(tokens[i])
                        .trim_end_matches(['.', ','])
                        .to_lowercase(),
                )
            {
                i += 1;
            }
            continue;
        }

        i += 1;
    }

    out
}

fn strip_edge_punct(tok: &str) -> &str {
    tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != ',')
}

fn strip_rp_prefix(tok: &str) -> &str {
    let b = tok.as_bytes();
    if b.len() > 3 && b[..3].eq_ignore_ascii_case(b"rp.") {
        &tok[3..]
    } else if b.len() > 2 && b[..2].eq_ignore_ascii_case(b"rp") && b[2].is_ascii_digit() {
        &tok[2..]
    } else {
        tok
    }
}

const MAX_PARSED_AMOUNT: i64 = 1_000_000_000_000;

fn parse_numeric_span(tokens: &[&str], start: usize) -> Option<(i64, usize)> {
    let trimmed_edge = tokens[start].trim_matches(|c: char| {
        !c.is_alphanumeric() && c != '.' && c != ',' && c != '-' && c != '\u{2212}'
    });
    if trimmed_edge.starts_with('-') || trimmed_edge.starts_with('\u{2212}') {
        // Negative numbers are rejected so refunds/offsets never silently become positive expenses.
        return None;
    }
    if start > 0 {
        let prev = tokens[start - 1].trim();
        if prev == "-" || prev == "\u{2212}" {
            return None;
        }
    }
    let raw = strip_rp_prefix(strip_edge_punct(tokens[start]));
    let raw = raw.trim_end_matches(['.', ',']);
    if raw.is_empty() || !raw.chars().next()?.is_ascii_digit() {
        return None;
    }

    let digit_end = raw
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || *c == ','))
        .map(|(idx, _)| idx)
        .unwrap_or(raw.len());
    let num_part = raw[..digit_end].trim_end_matches(['.', ',']);
    let attached_unit = raw[digit_end..].to_lowercase();

    if num_part.is_empty() || !num_part.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }

    // Parse attached unit or look ahead one token for unit word.
    let (unit, consumed) = if !attached_unit.is_empty() {
        (Some(normalize_unit(&attached_unit)?), 1) // e.g. returns None for "24jam" or "v60"
    } else if start + 1 < tokens.len() {
        let next = strip_edge_punct(tokens[start + 1])
            .trim_end_matches(['.', ','])
            .to_lowercase();
        if let Some(u) = normalize_unit(&next) {
            (Some(u), 2)
        } else {
            (None, 1)
        }
    } else {
        (None, 1)
    };

    let (value, has_thousands) = parse_localized_number(num_part)?;
    let amount_f = match unit {
        Some(Unit::Thousand) => value * 1_000.0,
        Some(Unit::Million) => value * 1_000_000.0,
        None => {
            // PRD 5.7 rule 1: Amounts from 1 to 999 are read as thousands.
            if (1.0..1000.0).contains(&value) && !has_thousands {
                value * 1_000.0
            } else {
                value
            }
        }
    };
    if !amount_f.is_finite() || amount_f <= 0.0 || amount_f > MAX_PARSED_AMOUNT as f64 {
        return None;
    }
    let amount = amount_f.round() as i64;

    Some((amount, consumed))
}

#[derive(Debug, Clone, Copy)]
enum Unit {
    Thousand,
    Million,
}

fn normalize_unit(unit: &str) -> Option<Unit> {
    match unit {
        "k" | "rb" | "ribu" => Some(Unit::Thousand),
        "jt" | "juta" => Some(Unit::Million),
        _ => None,
    }
}

/// PRD 5.7 rule 2: a dot or comma followed by exactly 3 digits (at end or before non-digit) is a thousands separator.
fn parse_localized_number(s: &str) -> Option<(f64, bool)> {
    let bytes = s.as_bytes();
    let mut normalized = String::with_capacity(s.len());
    let mut has_thousands = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'.' || b == b',' {
            let digit_run = bytes[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digit_run == 3 {
                // Thousands separator: skip.
                has_thousands = true;
                i += 1;
                continue;
            } else {
                // Decimal separator.
                normalized.push('.');
                i += 1;
                continue;
            }
        }
        if b.is_ascii_digit() {
            normalized.push(b as char);
        } else {
            return None;
        }
        i += 1;
    }
    normalized.parse::<f64>().ok().map(|v| (v, has_thousands))
}

fn slang_amount(word: &str) -> Option<i64> {
    match word {
        "gopek" => Some(500),
        "seceng" => Some(1_000),
        "goceng" => Some(5_000),
        "ceban" => Some(10_000),
        "noban" => Some(20_000),
        "gocap" => Some(50_000),
        "cepek" => Some(100_000),
        "gopekrb" => Some(500_000),
        "cetiau" => Some(1_000_000),
        _ => None,
    }
}

fn spoken_unit_digit(word: &str) -> Option<i64> {
    match word {
        "nol" | "kosong" => Some(0),
        "satu" | "se" => Some(1),
        "dua" => Some(2),
        "tiga" => Some(3),
        "empat" => Some(4),
        "lima" => Some(5),
        "enam" => Some(6),
        "tujuh" => Some(7),
        "delapan" => Some(8),
        "sembilan" => Some(9),
        _ => None,
    }
}

fn is_spoken_number_token(word: &str) -> bool {
    spoken_unit_digit(word).is_some()
        || matches!(
            word,
            "sepuluh"
                | "sebelas"
                | "belas"
                | "puluh"
                | "seratus"
                | "ratus"
                | "seribu"
                | "ribu"
                | "sejuta"
                | "juta"
                | "setengah"
                | "koma"
        )
}

fn parse_spoken_span(tokens: &[&str], start: usize) -> Option<(i64, usize, bool)> {
    let first = strip_edge_punct(tokens[start])
        .trim_end_matches(['.', ','])
        .to_lowercase();
    if !is_spoken_number_token(&first) {
        return None;
    }

    let mut end = start;
    let mut words: Vec<String> = Vec::new();
    while end < tokens.len() {
        let w = strip_edge_punct(tokens[end])
            .trim_end_matches(['.', ','])
            .to_lowercase();
        if is_spoken_number_token(&w) {
            words.push(w);
            end += 1;
        } else {
            break;
        }
    }

    if words.is_empty() {
        return None;
    }

    // Ambiguous pattern: two consecutive bare digits before optional "ribu"/"juta", e.g. "dua lima" or "dua lima juta".
    if words.len() >= 2
        && spoken_unit_digit(&words[0]).is_some()
        && spoken_unit_digit(&words[1]).is_some()
        && (words.len() == 2 || (words.len() == 3 && (words[2] == "ribu" || words[2] == "juta")))
    {
        let d1 = spoken_unit_digit(&words[0])?;
        let d2 = spoken_unit_digit(&words[1])?;
        let scale = if words.get(2).map(String::as_str) == Some("juta") {
            1_000_000
        } else {
            1_000
        };
        let val = (d1 * 10 + d2) * scale;
        return Some((val, words.len(), true));
    }

    // Require at least one scale/teen/ten word so "es teh dua gelas" doesn't treat "dua" as Rp2,000
    // when another amount follows — and if "dua" is the only word in a sentence ("kopi dua"), don't guess.
    let has_scale = words.iter().any(|w| {
        matches!(
            w.as_str(),
            "sepuluh"
                | "sebelas"
                | "belas"
                | "puluh"
                | "seratus"
                | "ratus"
                | "seribu"
                | "ribu"
                | "sejuta"
                | "juta"
                | "setengah"
        )
    });
    if !has_scale {
        return None;
    }

    let (total, has_explicit_currency_scale) = evaluate_indonesian_words(&words)?;
    let amount = if has_explicit_currency_scale {
        total
    } else if (1..1000).contains(&total) {
        // e.g. "dua puluh lima" -> 25,000 (1..999 read as thousands).
        total * 1_000
    } else {
        total
    };
    if amount <= 0 || amount > MAX_PARSED_AMOUNT {
        return None;
    }
    Some((amount, words.len(), false))
}

fn evaluate_indonesian_words(words: &[String]) -> Option<(i64, bool)> {
    // Special case: "setengah juta" = 500,000; "satu setengah juta" = 1,500,000.
    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut explicit_scale = false;
    let mut i = 0usize;

    while i < words.len() {
        let w = words[i].as_str();
        match w {
            "sepuluh" => current = current.checked_add(10)?,
            "sebelas" => current = current.checked_add(11)?,
            "seratus" => current = current.checked_add(100)?,
            "seribu" => {
                let term = (if current == 0 { 1i64 } else { current }).checked_mul(1_000)?;
                total = total.checked_add(term)?;
                current = 0;
                explicit_scale = true;
            }
            "sejuta" => {
                let term = (if current == 0 { 1i64 } else { current }).checked_mul(1_000_000)?;
                total = total.checked_add(term)?;
                current = 0;
                explicit_scale = true;
            }
            "belas" => {
                if current == 0 {
                    return None;
                }
                current = current.checked_add(10)?;
            }
            "puluh" => {
                current = if current == 0 {
                    10
                } else {
                    current.checked_mul(10)?
                };
            }
            "ratus" => {
                current = if current == 0 {
                    100
                } else {
                    current.checked_mul(100)?
                };
            }
            "ribu" => {
                let factor = if current == 0 { 1i64 } else { current };
                total = total.checked_add(factor.checked_mul(1_000)?)?;
                current = 0;
                explicit_scale = true;
            }
            "juta" => {
                let factor = if current == 0 { 1i64 } else { current };
                total = total.checked_add(factor.checked_mul(1_000_000)?)?;
                current = 0;
                explicit_scale = true;
            }
            "setengah" => {
                if i + 1 < words.len() && words[i + 1] == "juta" {
                    let base = if current > 0 { current } else { 0 };
                    let term = base.checked_mul(1_000_000)?.checked_add(500_000)?;
                    total = total.checked_add(term)?;
                    current = 0;
                    explicit_scale = true;
                    i += 1;
                } else if i + 1 < words.len() && words[i + 1] == "ribu" {
                    let term = current.checked_mul(1_000)?.checked_add(500)?;
                    total = total.checked_add(term)?;
                    current = 0;
                    explicit_scale = true;
                    i += 1;
                } else {
                    // e.g. "satu juta setengah"
                    if total >= 1_000_000 {
                        total = total.checked_add(500_000)?;
                    } else if total >= 1_000 {
                        total = total.checked_add(500)?;
                    } else {
                        current = current.checked_add(500)?;
                    }
                }
            }
            "koma" => {
                if i + 1 < words.len()
                    && let Some(dec) = spoken_unit_digit(&words[i + 1])
                {
                    let scale_after = words.get(i + 2).map(String::as_str);
                    if scale_after == Some("juta") {
                        let term = current
                            .checked_mul(1_000_000)?
                            .checked_add(dec.checked_mul(100_000)?)?;
                        total = total.checked_add(term)?;
                        current = 0;
                        explicit_scale = true;
                        i += 2;
                    } else if scale_after == Some("ribu") {
                        let term = current
                            .checked_mul(1_000)?
                            .checked_add(dec.checked_mul(100)?)?;
                        total = total.checked_add(term)?;
                        current = 0;
                        explicit_scale = true;
                        i += 2;
                    } else {
                        // Reject ambiguous trailing decimal like "satu juta koma lima" instead of yielding 1,005,000.
                        return None;
                    }
                } else {
                    return None;
                }
            }
            other => {
                let d = spoken_unit_digit(other)?;
                current = current.checked_add(d)?;
            }
        }
        if total > MAX_PARSED_AMOUNT || current > MAX_PARSED_AMOUNT {
            return None;
        }
        i += 1;
    }

    // Handle spoken shorthand like "satu juta lima ratus" (1,500,000) without trailing "ribu".
    let adjusted_current = if total >= 1_000_000 && (1..1000).contains(&current) {
        current * 1_000
    } else {
        current
    };
    let result = total.saturating_add(adjusted_current);
    if result <= 0 {
        None
    } else {
        Some((result, explicit_scale))
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }

    #[test]
    fn parses_every_row_of_prd_section_5_7() {
        // Row 1
        for input in [
            "kopi 29",
            "kopi 29k",
            "kopi 29rb",
            "kopi 29.000",
            "kopi 29,000",
        ] {
            let res = parse_input(input, today(), &[]);
            assert_eq!(res.items.len(), 1, "input: {input}");
            assert_eq!(res.items[0].name, "Kopi", "input: {input}");
            assert_eq!(res.items[0].amount, 29_000, "input: {input}");
            assert_eq!(res.items[0].category_id.as_deref(), Some("coffee"));
            assert!(!res.items[0].needs_check);
        }

        // Row 2
        for input in ["kos 1,5jt", "kos 1.5jt"] {
            let res = parse_input(input, today(), &[]);
            assert_eq!(res.items.len(), 1);
            assert_eq!(res.items[0].name, "Kos");
            assert_eq!(res.items[0].amount, 1_500_000);
            assert!(res.items[0].needs_check); // > Rp500,000
            assert_eq!(res.items[0].check_reason.as_deref(), Some("Check amount"));
        }

        // Row 3
        let res = parse_input("kos satu juta lima ratus ribu", today(), &[]);
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].name, "Kos");
        assert_eq!(res.items[0].amount, 1_500_000);
        assert!(res.items[0].needs_check);

        // Row 4: slang
        assert_eq!(
            parse_input("parkir goceng", today(), &[]).items[0].amount,
            5_000
        );
        assert_eq!(
            parse_input("rokok ceban", today(), &[]).items[0].amount,
            10_000
        );
        assert_eq!(
            parse_input("bensin gocap", today(), &[]).items[0].amount,
            50_000
        );

        // Row 5
        let res = parse_input("es teh dua gelas sepuluh ribu", today(), &[]);
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].name, "Es teh dua gelas");
        assert_eq!(res.items[0].amount, 10_000);

        // Row 6
        let res = parse_input("bensin 30, kemarin parkir 5", today(), &[]);
        assert_eq!(res.items.len(), 2);
        assert_eq!(res.items[0].name, "Bensin");
        assert_eq!(res.items[0].amount, 30_000);
        assert_eq!(res.items[0].spent_on, "2026-12-17");
        assert_eq!(res.items[1].name, "Parkir");
        assert_eq!(res.items[1].amount, 5_000);
        assert_eq!(res.items[1].spent_on, "2026-12-16");

        // Row 7
        let res = parse_input("kopi 29 ribu sama roti 12 ribu", today(), &[]);
        assert_eq!(res.items.len(), 2);
        assert_eq!(res.items[0].name, "Kopi");
        assert_eq!(res.items[0].amount, 29_000);
        assert_eq!(res.items[1].name, "Roti");
        assert_eq!(res.items[1].amount, 12_000);

        // Row 8
        let res = parse_input("nasi dan ayam 20 ribu", today(), &[]);
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].name, "Nasi dan ayam");
        assert_eq!(res.items[0].amount, 20_000);
    }

    #[test]
    fn handles_voice_rules_and_edge_cases() {
        // Amount without name -> "Expense", no category
        let res = parse_input("18 ribu", today(), &[]);
        assert_eq!(res.items[0].name, "Expense");
        assert_eq!(res.items[0].amount, 18_000);
        assert_eq!(res.items[0].category_id, None);

        // Ambiguous spoken number -> flagged needs_check, not auto-saved
        let eval = evaluate_voice_candidates(&["kopi dua lima".to_string()], today(), &[], false);
        assert!(!eval.auto_save);
        assert_eq!(eval.reason, "ambiguous");
        assert!(eval.parsed.items[0].needs_check);

        // Picks first of top 3 with valid amount
        let eval = evaluate_voice_candidates(
            &[
                "kopi susu".to_string(),
                "kopi susu delapan belas ribu".to_string(),
            ],
            today(),
            &[],
            false,
        );
        assert!(eval.auto_save);
        assert_eq!(eval.parsed.items[0].amount, 18_000);

        // Ask before saving voice disables auto-save
        let eval = evaluate_voice_candidates(&["kopi 18".to_string()], today(), &[], true);
        assert!(!eval.auto_save);
        assert_eq!(eval.reason, "confirm_enabled");

        // Above 500k disables auto-save
        let eval = evaluate_voice_candidates(&["sepatu 600".to_string()], today(), &[], false);
        assert!(!eval.auto_save);
        assert_eq!(eval.reason, "above_limit");

        // Multiple items disable auto-save
        let eval =
            evaluate_voice_candidates(&["kopi 20 terus roti 15".to_string()], today(), &[], false);
        assert!(!eval.auto_save);
        assert_eq!(eval.reason, "multiple_items");

        // Multiple numbers in one item -> last wins
        let res = parse_input("ayam 2 potong 25", today(), &[]);
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].amount, 25_000);

        // Reviewer regressions: negative rejected, sejuta+ratus, dua lima ribu ambiguous, overflow rejected.
        assert!(!parse_input("refund -50000", today(), &[]).has_any_amount);
        assert!(!parse_input("kopi -10", today(), &[]).has_any_amount);

        let sejuta = parse_input("kos sejuta lima ratus ribu", today(), &[]);
        assert_eq!(sejuta.items.len(), 1);
        assert_eq!(sejuta.items[0].amount, 1_500_000);

        let shorthand = parse_input("kos satu juta lima ratus", today(), &[]);
        assert_eq!(shorthand.items.len(), 1);
        assert_eq!(shorthand.items[0].amount, 1_500_000);

        let amb =
            evaluate_voice_candidates(&["kopi dua lima ribu".to_string()], today(), &[], false);
        assert!(!amb.auto_save);
        assert!(amb.parsed.items[0].needs_check);
        assert_eq!(amb.parsed.items[0].amount, 25_000);

        assert!(!parse_input("test 99999999999999jt", today(), &[]).has_any_amount);

        // Regression: "satu juta koma lima" must NOT silently produce 1,005,000.
        assert!(!parse_input("kos satu juta koma lima", today(), &[]).has_any_amount);
        let koma_jt = parse_input("kos satu koma lima juta", today(), &[]);
        assert_eq!(koma_jt.items.len(), 1);
        assert_eq!(koma_jt.items[0].amount, 1_500_000);

        // Trailing punctuation, unicode/spaced minus, spoken overflow, and huge input guard.
        assert_eq!(
            parse_input("kos 1,5 jt.", today(), &[]).items[0].amount,
            1_500_000
        );
        assert_eq!(
            parse_input("parkir goceng.", today(), &[]).items[0].amount,
            5_000
        );
        assert_eq!(
            parse_input("kos dua juta.", today(), &[]).items[0].amount,
            2_000_000
        );
        assert!(!parse_input("refund \u{2212}50000", today(), &[]).has_any_amount);
        assert!(!parse_input("refund - 50000", today(), &[]).has_any_amount);
        assert!(
            !parse_input(
                "sembilan ratus ratus ratus ratus ratus ratus ratus ratus",
                today(),
                &[]
            )
            .has_any_amount
        );
        assert!(!parse_input(&"dan satu ".repeat(200), today(), &[]).has_any_amount);
    }
}
