use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;

const VALID_CATEGORIES: &[&str] = &[
    "meal",
    "snack",
    "coffee",
    "groceries",
    "shopping",
    "personal_care",
    "health",
    "transport",
    "bills",
    "subscription",
    "entertainment",
    "transfer",
];

fn normalize_text(input: &str) -> String {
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

fn parse_csv_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' && current.is_empty() {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

fn main() {
    let csv_path = Path::new("../docs/category_seed.csv");
    println!("cargo:rerun-if-changed={}", csv_path.display());

    let raw = fs::read_to_string(csv_path).expect("read docs/category_seed.csv");
    let mut lines = raw.lines();
    let _header = lines.next().expect("category_seed.csv header");

    let mut raw_rows: usize = 0;
    let mut max_words: usize = 0;
    let mut map: BTreeMap<String, String> = BTreeMap::new();

    for line in lines {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            continue;
        }
        raw_rows += 1;
        let fields = parse_csv_row(trimmed);
        assert!(
            fields.len() >= 2,
            "invalid row in category_seed.csv: {trimmed}"
        );
        let key = normalize_text(&fields[0]);
        let cat = fields[1].trim().to_lowercase();
        assert!(
            !key.is_empty(),
            "empty normalized keyword at row {raw_rows}"
        );
        assert!(
            VALID_CATEGORIES.contains(&cat.as_str()),
            "invalid category '{cat}' for keyword '{key}'"
        );
        let words = key.split(' ').count();
        if words > max_words {
            max_words = words;
        }
        if let Some(prev) = map.insert(key.clone(), cat.clone()) {
            assert_eq!(
                prev, cat,
                "conflicting categories for normalized keyword '{key}': '{prev}' vs '{cat}'"
            );
        }
    }

    let mut code = String::with_capacity(map.len() * 28 + 256);
    code.push_str(&format!(
        "pub const SEED_RAW_ROW_COUNT: usize = {raw_rows};\n"
    ));
    code.push_str(&format!("pub const SEED_MAX_WORDS: usize = {max_words};\n"));
    code.push_str("pub static SEED_ENTRIES: &[(&str, &str)] = &[\n");
    for (k, v) in &map {
        code.push_str(&format!("    ({k:?}, {v:?}),\n"));
    }
    code.push_str("];\n");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let out_path = Path::new(&out_dir).join("seed_dict.rs");
    fs::write(out_path, code).expect("write seed_dict.rs");
}
