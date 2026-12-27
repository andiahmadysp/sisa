use std::borrow::Cow;
use std::fmt::Write;

pub const CSV_HEADER: &str =
    "id,spent_on,name,amount,category_id,source,is_estimate,excluded_from_stats\n";

/// Lightweight export row shared by local mobile storage and server export endpoint.
pub struct CsvEntryRow<'a> {
    pub id: &'a str,
    pub spent_on: &'a str,
    pub name: &'a str,
    pub amount: i64,
    pub category_id: &'a str,
    pub source: &'a str,
    pub is_estimate: bool,
    pub excluded_from_stats: bool,
}

/// Neutralize spreadsheet formula triggers per OWASP CSV Injection guidance (CWE-1236).
pub fn neutralize_csv_cell(value: &str) -> Cow<'_, str> {
    let starts_dangerous_raw = matches!(value.chars().next(), Some('\t' | '\r' | '\n'));
    let trimmed = value.trim_start();
    let starts_dangerous_trimmed = matches!(
        trimmed.chars().next(),
        Some('=' | '+' | '-' | '@' | '\t' | '\r' | '\n' | '＝' | '＋' | '－' | '＠')
    );
    if starts_dangerous_raw || starts_dangerous_trimmed {
        let mut out = String::with_capacity(value.len() + 1);
        out.push('\'');
        out.push_str(value);
        Cow::Owned(out)
    } else {
        Cow::Borrowed(value)
    }
}

fn push_csv_field(out: &mut String, raw: &str, neutralize: bool) {
    let val = if neutralize {
        neutralize_csv_cell(raw)
    } else {
        Cow::Borrowed(raw)
    };
    let needs_quote = val.contains([',', '"', '\n', '\r']);
    if needs_quote {
        out.push('"');
        for ch in val.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(&val);
    }
}

/// Write RFC 4180 CSV with formula-injection neutralization shared by core and server.
pub fn write_entries_csv<'a>(rows: impl IntoIterator<Item = CsvEntryRow<'a>>) -> String {
    let mut out = String::with_capacity(CSV_HEADER.len() + 1024);
    out.push_str(CSV_HEADER);
    for row in rows {
        push_csv_field(&mut out, row.id, true);
        out.push(',');
        push_csv_field(&mut out, row.spent_on, true);
        out.push(',');
        push_csv_field(&mut out, row.name, true);
        out.push(',');
        let _ = write!(out, "{}", row.amount);
        out.push(',');
        push_csv_field(&mut out, row.category_id, true);
        out.push(',');
        push_csv_field(&mut out, row.source, true);
        out.push(',');
        out.push_str(if row.is_estimate { "true" } else { "false" });
        out.push(',');
        out.push_str(if row.excluded_from_stats {
            "true"
        } else {
            "false"
        });
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_rfc4180_and_neutralizes_formula_injection() {
        let csv = write_entries_csv([
            CsvEntryRow {
                id: "1",
                spent_on: "2026-12-17",
                name: "=HYPERLINK(\"http://evil\", \"Click\")",
                amount: 15_000,
                category_id: "meal",
                source: "text",
                is_estimate: false,
                excluded_from_stats: false,
            },
            CsvEntryRow {
                id: "2",
                spent_on: "2026-12-17",
                name: "  +SUM(A1:A2)",
                amount: 20_000,
                category_id: "snack",
                source: "text",
                is_estimate: true,
                excluded_from_stats: true,
            },
            CsvEntryRow {
                id: "3",
                spent_on: "2026-12-17",
                name: "Nasi, ayam \"spesial\"",
                amount: 25_000,
                category_id: "meal",
                source: "text",
                is_estimate: false,
                excluded_from_stats: false,
            },
        ]);
        assert!(csv.contains("\"'=HYPERLINK(\"\"http://evil\"\", \"\"Click\"\")\""));
        assert!(csv.contains("'  +SUM(A1:A2)"));
        assert!(csv.contains("\"Nasi, ayam \"\"spesial\"\"\""));
    }
}
