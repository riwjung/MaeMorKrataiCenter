//! The daily `updated` / `version` bump (SPEC-002b section 6). Asia/Bangkok is UTC+7 with
//! no daylight saving time. The D1 adapter applies the same rule in SQL
//! (`adapters::d1_master_data::daily::DAILY_BUMP_SQL`); the memory adapter uses
//! `bump_version`. `tests/d1_write/engine.rs` asserts both agree on real local D1.

const BANGKOK_OFFSET_SECS: u64 = 7 * 3600;

/// `YYYY-MM-DD` in Asia/Bangkok for a Unix time in seconds.
pub fn bangkok_date(now_secs: u64) -> String {
    let days = (now_secs + BANGKOK_OFFSET_SECS) / 86_400;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX / 2));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 to a proleptic Gregorian date (H. Hinnant, `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

fn is_date_shape(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Replaces a trailing `-YYYY-MM-DD` with `-<today>`, or appends `-<today>`. Same match as
/// the SQL `GLOB '*-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'`.
pub fn bump_version(version: &str, today: &str) -> String {
    let bytes = version.as_bytes();
    let n = bytes.len();
    if n >= 11 && bytes[n - 11] == b'-' && is_date_shape(&bytes[n - 10..]) {
        format!("{}{today}", &version[..n - 10])
    } else {
        format!("{version}-{today}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangkok_date_switches_at_17_00_utc() {
        assert_eq!(bangkok_date(1_795_194_000), "2026-11-21"); // 2026-11-20T17:00:00Z
        assert_eq!(bangkok_date(1_795_193_999), "2026-11-20");
        assert_eq!(bangkok_date(1_792_454_400), "2026-10-20");
        assert_eq!(bangkok_date(0), "1970-01-01");
        assert_eq!(bangkok_date(1_709_164_800), "2024-02-29");
    }

    #[test]
    fn bump_version_matches_the_spec_examples() {
        assert_eq!(
            bump_version("daily-v1-draft-2026-10-20", "2026-11-21"),
            "daily-v1-draft-2026-11-21"
        );
        assert_eq!(
            bump_version("daily-v1", "2026-11-21"),
            "daily-v1-2026-11-21"
        );
    }

    #[test]
    fn bump_version_edge_cases_match_the_sql_glob() {
        assert_eq!(
            bump_version("2026-10-20", "2026-11-21"),
            "2026-10-20-2026-11-21"
        );
        assert_eq!(bump_version("", "2026-11-21"), "-2026-11-21");
        assert_eq!(
            bump_version("x-2026-10-2", "2026-11-21"),
            "x-2026-10-2-2026-11-21"
        );
        assert_eq!(bump_version("-2026-10-20", "2026-11-21"), "-2026-11-21");
        assert_eq!(
            bump_version("ร่าง-2026-10-20", "2026-11-21"),
            "ร่าง-2026-11-21"
        );
    }
}
