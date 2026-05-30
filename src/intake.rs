//! Cadence record intake: walk the year's daily/weekly/monthly records.
//!
//! In v0.1, if the cadence CLI is absent, the module returns empty lists
//! and logs a warning. The dry-run path works on stub data regardless.
//!
//! Note: `eprintln!` is allowed here because this is the diagnostic/warning
//! surface for the intake module — not end-user output, but degradation notices.
#![allow(clippy::print_stderr)]

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A summary record extracted from the cadence substrate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CadenceRecord {
    /// ULID of the record.
    pub id: String,
    /// Record type: "daily" | "weekly" | "monthly" | "yearly".
    pub kind: String,
    /// Human-readable summary, typically a few sentences.
    pub summary: String,
    /// ISO 8601 date the record covers.
    pub date: String,
}

/// Collected cadence records for a given year.
#[derive(Debug, Default)]
pub struct YearIntake {
    /// Up to 30 representative daily records (selected by heuristic).
    pub daily: Vec<CadenceRecord>,
    /// Up to 6 weekly records, one per two months.
    pub weekly: Vec<CadenceRecord>,
    /// Up to 12 monthly records.
    pub monthly: Vec<CadenceRecord>,
    /// ULIDs of all weekly+monthly records, for the cadence record sources field.
    pub source_ulids: Vec<String>,
}

/// Attempt to load cadence records for the given year.
///
/// Returns an empty `YearIntake` (with a warning) when the cadence CLI is
/// absent, the data directory does not exist, or records cannot be parsed.
/// This allows `--dry-run` and tests to proceed without a live cadence
/// substrate.
///
/// # Errors
///
/// Never returns an error — instead logs warnings and degrades gracefully.
#[must_use]
pub fn load_year(year: u32, data_root: &Path) -> YearIntake {
    let year_dir = data_root.join(year.to_string());
    if !year_dir.exists() {
        eprintln!("warning: cadence data dir {year_dir:?} not found; using empty intake");
        return YearIntake::default();
    }
    let mut intake = YearIntake::default();

    // Load monthly records (all 12 if present).
    let monthly_dir = year_dir.join("monthly");
    intake.monthly = load_records_dir(&monthly_dir, 12);

    // Load weekly records (up to 6, evenly spaced).
    let weekly_dir = year_dir.join("weekly");
    let all_weekly = load_records_dir(&weekly_dir, 52);
    intake.weekly = subsample(all_weekly, 6);

    // Load daily records (up to 30, select by content heuristic).
    let daily_dir = year_dir.join("daily");
    let all_daily = load_records_dir(&daily_dir, 366);
    intake.daily = subsample(all_daily, 30);

    // Collect ULIDs from weekly+monthly for sources field.
    intake.source_ulids = intake
        .weekly
        .iter()
        .chain(intake.monthly.iter())
        .map(|r| r.id.clone())
        .collect();

    intake
}

/// Load cadence record JSON files from a directory, up to `limit`.
fn load_records_dir(dir: &Path, limit: usize) -> Vec<CadenceRecord> {
    if !dir.exists() {
        return Vec::new();
    }
    let mut records = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();

    for path in paths.into_iter().take(limit) {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        match serde_json::from_str::<CadenceRecord>(&content) {
            Ok(record) => records.push(record),
            Err(e) => eprintln!("warning: could not parse cadence record {path:?}: {e}"),
        }
    }
    records
}

/// Subsample a list to at most `n` evenly-spaced elements.
///
/// Uses integer arithmetic only to avoid `float_arithmetic` and `as_conversions`
/// lint violations. Each of the `n` selected indices is `i * len / n` (integer
/// division), which distributes evenly across the full range.
fn subsample(mut records: Vec<CadenceRecord>, n: usize) -> Vec<CadenceRecord> {
    if records.len() <= n {
        return records;
    }
    let len = records.len();
    let mut result = Vec::with_capacity(n);
    for i in 0..n {
        // i * len / n — integer arithmetic, no floats, no truncation surprise.
        let idx = (i * len / n).min(len - 1);
        result.push(records.swap_remove(idx));
    }
    result.sort_by(|a, b| a.date.cmp(&b.date));
    result
}

/// Build a stub `YearIntake` for testing and dry-run.
#[must_use]
pub fn stub_intake(year: u32) -> YearIntake {
    let daily: Vec<CadenceRecord> = (1u32..=30)
        .map(|i| CadenceRecord {
            id: format!("01HTEST{i:08X}00000000000000"),
            kind: "daily".to_owned(),
            summary: format!("Day {i} of {year}: worked on wintermute projects."),
            date: format!("{year}-01-{i:02}"),
        })
        .collect();
    let weekly: Vec<CadenceRecord> = (1u32..=6)
        .map(|i| CadenceRecord {
            id: format!("01HTEST{i:08X}11111111111111"),
            kind: "weekly".to_owned(),
            summary: format!("Week {i} of {year}: steady progress, shipped two features."),
            date: format!("{year}-{:02}-01", i * 2),
        })
        .collect();
    let monthly: Vec<CadenceRecord> = (1u32..=12)
        .map(|i| CadenceRecord {
            id: format!("01HTEST{i:08X}22222222222222"),
            kind: "monthly".to_owned(),
            summary: format!("Month {i} of {year}: completed milestones, refined tools."),
            date: format!("{year}-{i:02}-01"),
        })
        .collect();

    let source_ulids: Vec<String> = weekly
        .iter()
        .chain(monthly.iter())
        .map(|r| r.id.clone())
        .collect();

    YearIntake {
        daily,
        weekly,
        monthly,
        source_ulids,
    }
}
