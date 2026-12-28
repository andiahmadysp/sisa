use thiserror::Error;

/// Canonical Indonesian rupiah integer amount.
pub type Rupiah = i64;

/// Rounding quantum required by PRD Section 8.1.
pub const FLOOR_QUANTUM: Rupiah = 500;

/// Maximum accepted rupiah amount (Rp 10 trillion) to prevent i64/SQLite overflow.
pub const MAX_RUPIAH: Rupiah = 10_000_000_000_000;

/// Maximum amount that voice auto-save accepts without asking (PRD Section 5.5).
pub const VOICE_AUTO_SAVE_LIMIT: Rupiah = 500_000;

#[derive(Debug, Error)]
#[cfg_attr(feature = "ffi", derive(uniffi::Error))]
#[cfg_attr(feature = "ffi", uniffi(flat_error))]
pub enum SisaError {
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Authentication required: {0}")]
    Unauthorized(String),
    #[error("Server error: {0}")]
    Server(String),
}

/// Round down to the nearest Rp500, clamping negatives to 0 (PRD Section 8.1).
pub fn floor500(value: Rupiah) -> Rupiah {
    if value <= 0 {
        0
    } else {
        (value / FLOOR_QUANTUM) * FLOOR_QUANTUM
    }
}

/// Format an integer rupiah value as `Rp29,000` or `-Rp29,000` (PRD Section 7.6).
pub fn format_rp(value: Rupiah) -> String {
    let abs = value.unsigned_abs();
    let raw = abs.to_string();
    let mut grouped = String::with_capacity(raw.len() + raw.len() / 3);
    for (idx, ch) in raw.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let formatted: String = grouped.chars().rev().collect();
    if value < 0 {
        format!("-Rp{formatted}")
    } else {
        format!("Rp{formatted}")
    }
}

/// Short money format without prefix for chips and chart labels: `18k`, `1.5M`, `500`.
pub fn format_short_plain(value: Rupiah) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format_short_unsigned(value.unsigned_abs(), sign)
}

fn format_short_unsigned(abs: u64, sign: &str) -> String {
    if abs >= 1_000_000 {
        let tenths = (abs.saturating_add(50_000)) / 100_000;
        if tenths.is_multiple_of(10) {
            format!("{sign}{}M", tenths / 10)
        } else {
            format!("{sign}{}.{}M", tenths / 10, tenths % 10)
        }
    } else if abs >= 1_000 {
        let k = (abs.saturating_add(500)) / 1_000;
        if k >= 1_000 {
            format!("{sign}1M")
        } else {
            format!("{sign}{k}k")
        }
    } else {
        format!("{sign}{abs}")
    }
}

/// Short money format with `Rp` prefix: `Rp900k`, `Rp1.5M`, `Rp500`.
pub fn format_short_rp(value: Rupiah) -> String {
    if value < 0 {
        format!("-Rp{}", format_short_unsigned(value.unsigned_abs(), ""))
    } else {
        format!("Rp{}", format_short_unsigned(value.unsigned_abs(), ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor500_rounds_down_and_clamps() {
        assert_eq!(floor500(-1000), 0);
        assert_eq!(floor500(0), 0);
        assert_eq!(floor500(499), 0);
        assert_eq!(floor500(500), 500);
        assert_eq!(floor500(23_999), 23_500);
        assert_eq!(floor500(39_499), 39_000);
    }

    #[test]
    fn formats_rupiah_matching_prd() {
        assert_eq!(format_rp(0), "Rp0");
        assert_eq!(format_rp(29_000), "Rp29,000");
        assert_eq!(format_rp(1_500_000), "Rp1,500,000");
        assert_eq!(format_rp(-222_000), "-Rp222,000");
        assert_eq!(format_short_plain(18_000), "18k");
        assert_eq!(format_short_plain(39_000), "39k");
        assert_eq!(format_short_plain(999_500), "1M");
        assert_eq!(format_short_rp(900_000), "Rp900k");
        assert_eq!(format_short_rp(1_500_000), "Rp1.5M");
        assert_eq!(format_short_rp(2_000_000), "Rp2M");
        assert!(!format_short_rp(i64::MIN).contains("--"));
    }
}
