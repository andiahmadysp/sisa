use std::collections::HashMap;

use crate::models::{CategoryInfo, CategoryRule};

// Generated at compile time by core/build.rs from docs/category_seed.csv (sorted, deduplicated, validated).
include!(concat!(env!("OUT_DIR"), "/seed_dict.rs"));

const BUILTIN_CATEGORIES: &[(&str, &str, i32)] = &[
    ("meal", "Meals", 1),
    ("snack", "Snacks", 2),
    ("coffee", "Coffee", 3),
    ("groceries", "Groceries", 4),
    ("shopping", "Shopping", 5),
    ("personal_care", "Personal care", 6),
    ("health", "Health", 7),
    ("transport", "Transport", 8),
    ("bills", "Bills", 9),
    ("subscription", "Subscriptions", 10),
    ("entertainment", "Entertainment", 11),
    ("transfer", "Transfer", 12),
];

/// Pre-normalized user category rule matcher cached inside `Store` to avoid rebuilding per call.
#[derive(Debug, Default, Clone)]
pub struct UserRuleMatcher {
    rules: HashMap<String, &'static str>,
    max_words: usize,
}

impl UserRuleMatcher {
    pub fn from_rules(user_rules: &[CategoryRule]) -> Self {
        let mut rules = HashMap::with_capacity(user_rules.len());
        let mut max_words = 0usize;
        for rule in user_rules {
            let norm = normalize_text(&rule.keyword);
            if !norm.is_empty()
                && let Some(code) = canonical_category_code(&rule.category_id)
            {
                let words = norm.split(' ').count();
                if words > max_words {
                    max_words = words;
                }
                rules.insert(norm, code);
            }
        }
        Self { rules, max_words }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

pub fn default_categories() -> Vec<CategoryInfo> {
    BUILTIN_CATEGORIES
        .iter()
        .map(|(id, name, sort_order)| CategoryInfo {
            id: (*id).to_string(),
            name: (*name).to_string(),
            sort_order: *sort_order,
        })
        .collect()
}

pub fn canonical_category_code(code: &str) -> Option<&'static str> {
    BUILTIN_CATEGORIES
        .iter()
        .find(|(id, _, _)| *id == code)
        .map(|(id, _, _)| *id)
}

pub fn category_label(code: &str) -> Option<&'static str> {
    BUILTIN_CATEGORIES
        .iter()
        .find(|(id, _, _)| *id == code)
        .map(|(_, name, _)| *name)
}

/// Filter and report code for entries without a known category. Never stored on an entry.
pub const UNCATEGORIZED: &str = "uncategorized";

pub fn is_valid_category(code: &str) -> bool {
    category_label(code).is_some()
}

/// Normalize text: lowercase, turn punctuation into spaces, collapse whitespace (PRD Section 9.1).
pub fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Normalize text and record `(start, end)` byte spans of each space-separated word without allocating `Vec<String>`.
fn normalize_with_spans(input: &str) -> (String, Vec<(usize, usize)>) {
    let norm = normalize_text(input);
    if norm.is_empty() {
        return (norm, Vec::new());
    }
    let mut spans = Vec::new();
    let mut start = 0usize;
    for (idx, b) in norm.bytes().enumerate() {
        if b == b' ' {
            spans.push((start, idx));
            start = idx + 1;
        }
    }
    spans.push((start, norm.len()));
    (norm, spans)
}

pub fn tokenize(input: &str) -> Vec<String> {
    let norm = normalize_text(input);
    if norm.is_empty() {
        Vec::new()
    } else {
        norm.split(' ').map(str::to_string).collect()
    }
}

pub fn seed_dictionary_count() -> usize {
    SEED_ENTRIES.len()
}

pub fn seed_raw_row_count() -> usize {
    SEED_RAW_ROW_COUNT
}

/// Categorize an expense name using a precomputed `UserRuleMatcher` (PRD Section 9).
pub fn categorize_with_matcher(name: &str, matcher: &UserRuleMatcher) -> Option<String> {
    let (norm, spans) = normalize_with_spans(name);
    if spans.is_empty() {
        return None;
    }

    // Rule 2: user's own rules first.
    if !matcher.is_empty()
        && let Some(cat) = best_phrase_match(&norm, &spans, matcher.max_words, |phrase| {
            matcher.rules.get(phrase).copied()
        })
    {
        return Some(cat.to_string());
    }

    // Rule 2 & 3: compile-time sorted seed dictionary (longest phrase wins, tie -> leftmost).
    best_phrase_match(&norm, &spans, SEED_MAX_WORDS, seed_lookup).map(str::to_string)
}

/// Convenience wrapper for callers that don't hold a cached `UserRuleMatcher`.
pub fn categorize(name: &str, user_rules: &[CategoryRule]) -> Option<String> {
    if user_rules.is_empty() {
        let (norm, spans) = normalize_with_spans(name);
        if spans.is_empty() {
            return None;
        }
        return best_phrase_match(&norm, &spans, SEED_MAX_WORDS, seed_lookup).map(str::to_string);
    }
    let matcher = UserRuleMatcher::from_rules(user_rules);
    categorize_with_matcher(name, &matcher)
}

fn seed_lookup(phrase: &str) -> Option<&'static str> {
    SEED_ENTRIES
        .binary_search_by_key(&phrase, |(k, _)| *k)
        .ok()
        .map(|idx| SEED_ENTRIES[idx].1)
}

/// Find the matching phrase with the most words; on a tie, prefer the leftmost start index.
fn best_phrase_match<F>(
    norm: &str,
    spans: &[(usize, usize)],
    dict_max_words: usize,
    lookup: F,
) -> Option<&'static str>
where
    F: Fn(&str) -> Option<&'static str>,
{
    let max_phrase_len = spans.len().min(dict_max_words);
    for len in (1..=max_phrase_len).rev() {
        for start in 0..=(spans.len() - len) {
            let byte_start = spans[start].0;
            let byte_end = spans[start + len - 1].1;
            if let Some(cat) = lookup(&norm[byte_start..byte_end]) {
                return Some(cat);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(keyword: &str, category_id: &str) -> CategoryRule {
        CategoryRule {
            user_id: "u1".to_string(),
            keyword: keyword.to_string(),
            category_id: category_id.to_string(),
            updated_at: "2026-12-27T00:00:00.000Z".to_string(),
        }
    }

    #[test]
    fn loads_all_1300_seed_keywords() {
        assert_eq!(seed_raw_row_count(), 1300);
        assert_eq!(seed_dictionary_count(), 1297);
        assert_eq!(SEED_MAX_WORDS, 3);
    }

    #[test]
    fn intentionally_omitted_words_stay_uncategorized() {
        for word in ["tiket", "sewa", "cuci", "paket", "grab"] {
            assert_eq!(categorize(word, &[]), None, "expected None for {word}");
        }
    }

    #[test]
    fn tie_breaks_leftmost_and_longest_wins() {
        assert_eq!(categorize("nasi telur", &[]), Some("meal".to_string()));
        assert_eq!(
            categorize("dada ayam goreng", &[]),
            Some("groceries".to_string())
        );
        assert_eq!(categorize("kopi susu", &[]), Some("coffee".to_string()));
        assert_eq!(
            categorize("es teh dua gelas", &[]),
            Some("snack".to_string())
        );
        assert_eq!(categorize("K-24 obat", &[]), Some("health".to_string()));
        assert_eq!(
            categorize("Mr.DIY lampu", &[]),
            Some("shopping".to_string())
        );
        // Word boundary safety: "bayam" must not match "ayam".
        assert_ne!(categorize("bayam", &[]), Some("meal".to_string()));
    }

    #[test]
    fn user_rules_override_builtin_dictionary() {
        let rules = vec![
            rule("grab", "transport"),
            rule("kopi susu", "snack"),
            rule("warung makan mas budi jaya sentosa abadi", "meal"),
        ];
        let matcher = UserRuleMatcher::from_rules(&rules);
        assert_eq!(
            categorize_with_matcher("Grab", &matcher),
            Some("transport".to_string())
        );
        assert_eq!(
            categorize_with_matcher("Kopi susu pagi", &matcher),
            Some("snack".to_string())
        );
        assert_eq!(
            categorize_with_matcher("Warung makan mas budi jaya sentosa abadi", &matcher),
            Some("meal".to_string())
        );
    }

    #[test]
    fn unknown_names_do_not_guess() {
        assert_eq!(categorize("xyz merchant 99", &[]), None);
        assert_eq!(categorize("   !!!   ", &[]), None);
    }
}
