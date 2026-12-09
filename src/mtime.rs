//! Modification-time filtering: `--modified-before`, `--modified-since`, and
//! `--show-mtime`, plus the relative-age syntax shared with `--older-than`.
//!
//! # Time specifications
//!
//! A [`TimeSpec`] is either relative to the moment the run starts or an
//! absolute local time:
//!
//! | Form                  | Meaning                                   |
//! |-----------------------|-------------------------------------------|
//! | `36h`                 | 36 hours ago                              |
//! | `7d`                  | 7 days ago                                |
//! | `2w`                  | 14 days ago                               |
//! | `3m`                  | 90 days ago (a month is 30 days)          |
//! | `1y`                  | 365 days ago                              |
//! | `2025-01-01`          | local midnight at the start of that day   |
//! | `2025-01-01T13:30`    | that local time (seconds optional)        |
//! | `2025-01-01T13:30Z`   | RFC 3339, with `Z` or an offset           |
//!
//! Months and years are fixed lengths rather than calendar arithmetic, so the
//! same spec always means the same number of seconds, whatever the date and
//! time zone — the convention `find -mtime` users expect in days.
//!
//! A bare number is rejected for these flags: `--modified-before 7` could mean
//! seven days, hours, or the year 7. `--older-than` keeps accepting a bare day
//! count, as it always has (see [`parse_days`]).
//!
//! # Directories
//!
//! After [`apply_rollup`], a directory's `mtime` is the **newest** modification
//! anywhere in its subtree, its own included: "when did anything in here last
//! change?". So `--modified-before 1y` keeps a directory only when nothing
//! beneath it changed in the last year — it is safe to archive as a whole —
//! and `--modified-since 7d` keeps every directory on the path to something
//! changed this week. This differs from access age, where a directory reports
//! its *oldest* leaf, because the questions differ: purge risk is decided by
//! the stalest file, staleness of a whole tree by its freshest one.
//!
//! Unlike atime, reading a directory does not change its mtime, so a
//! directory's own value is meaningful and is part of the rollup: deleting a
//! file is a modification of the tree even though no remaining file shows it.

use crate::data::FileEntry;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

const SECS_PER_HOUR: u64 = 3_600;
const SECS_PER_DAY: u64 = 86_400;

/// A point in time given on the command line, resolved against "now" later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSpec {
    kind: Kind,
    /// The text as given, for messages and the JSON `scan_info` block.
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// This many seconds before the run started.
    Ago(u64),
    /// An absolute Unix time.
    At(i64),
}

impl TimeSpec {
    /// The instant this spec names, as Unix seconds, given the run's `now`.
    ///
    /// Times before the epoch saturate to 0, the earliest mtime rudu records.
    pub fn cutoff(&self, now: u64) -> u64 {
        match self.kind {
            Kind::Ago(secs) => now.saturating_sub(secs),
            Kind::At(t) => t.max(0) as u64,
        }
    }

    /// The spec exactly as the user wrote it.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for TimeSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Splits `"12d"` into `(12, "d")`. The number must be a whole, non-negative
/// integer; `None` when there is no leading number at all.
fn split_amount(s: &str) -> Option<(Result<u64, String>, &str)> {
    let digits = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if digits == 0 {
        return None;
    }
    let (num, unit) = s.split_at(digits);
    let amount = num
        .parse::<u64>()
        .map_err(|_| format!("'{num}' is too large"));
    Some((amount, unit.trim()))
}

/// Days per relative unit (`d`, `w`, `m`, `y`).
fn unit_days(unit: &str) -> Option<u64> {
    Some(match unit.to_ascii_lowercase().as_str() {
        "d" | "day" | "days" => 1,
        "w" | "week" | "weeks" => 7,
        "m" | "month" | "months" => 30,
        "y" | "year" | "years" => 365,
        _ => return None,
    })
}

/// Parses an age in whole days: a bare number (`100`, as `--older-than` has
/// always taken) or a number with a unit (`100d`, `2w`, `3m`, `1y`).
///
/// Used by `--older-than` for scans and for `rudu rm`.
pub fn parse_days(input: &str) -> Result<u64, String> {
    let s = input.trim();
    let Some((amount, unit)) = split_amount(s) else {
        return Err(format!(
            "invalid age '{input}': expected a number of days, or a number \
             with a unit (e.g. 100, 100d, 2w, 3m, 1y)"
        ));
    };
    let amount = amount.map_err(|e| format!("invalid age '{input}': {e}"))?;
    let per = if unit.is_empty() {
        1
    } else {
        unit_days(unit).ok_or_else(|| {
            format!(
                "invalid age '{input}': unknown unit '{unit}' (expected d, w, m \
                 for 30 days, or y for 365 days)"
            )
        })?
    };
    amount
        .checked_mul(per)
        .ok_or_else(|| format!("invalid age '{input}': value is too large"))
}

/// Parses a [`TimeSpec`]: a relative age with a unit, or an absolute date or
/// date-time (see the module docs for every accepted form).
pub fn parse_time_spec(input: &str) -> Result<TimeSpec, String> {
    let s = input.trim();

    // Absolute forms all start with a four-digit year and a dash.
    if s.len() >= 10 && s.as_bytes()[4] == b'-' {
        return parse_absolute(s)
            .map(|t| TimeSpec {
                kind: Kind::At(t),
                text: s.to_string(),
            })
            .ok_or_else(|| {
                format!(
                    "invalid time '{input}': expected YYYY-MM-DD, \
                     YYYY-MM-DDTHH:MM[:SS], or RFC 3339"
                )
            });
    }

    let Some((amount, unit)) = split_amount(s) else {
        return Err(format!(
            "invalid time '{input}': expected an age such as 7d, 2w, 3m, 1y or \
             36h, or a date such as 2025-01-01"
        ));
    };
    let amount = amount.map_err(|e| format!("invalid time '{input}': {e}"))?;
    if unit.is_empty() {
        return Err(format!(
            "invalid time '{input}': add a unit, e.g. {amount}d for days \
             (h, d, w, m = 30 days, y = 365 days)"
        ));
    }
    let per = match unit.to_ascii_lowercase().as_str() {
        "h" | "hour" | "hours" => SECS_PER_HOUR,
        other => {
            unit_days(other).ok_or_else(|| {
                format!(
                    "invalid time '{input}': unknown unit '{unit}' (expected h, \
                     d, w, m for 30 days, or y for 365 days)"
                )
            })? * SECS_PER_DAY
        }
    };
    let secs = amount
        .checked_mul(per)
        .ok_or_else(|| format!("invalid time '{input}': value is too large"))?;
    Ok(TimeSpec {
        kind: Kind::Ago(secs),
        text: s.to_string(),
    })
}

/// `YYYY-MM-DD`, `YYYY-MM-DD[T ]HH:MM[:SS]` (local time), or RFC 3339.
fn parse_absolute(s: &str) -> Option<i64> {
    use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};

    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp());
    }
    let naive = if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        d.and_hms_opt(0, 0, 0)?
    } else {
        let s = s.replacen(' ', "T", 1);
        NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S")
            .or_else(|_| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M"))
            .ok()?
    };
    // `earliest` resolves a time that occurs twice (a DST fall-back hour) to
    // its first occurrence; a time skipped by a spring-forward has none.
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|t| t.timestamp())
}

/// Formats a Unix timestamp as local `YYYY-MM-DD HH:MM`.
///
/// Finer than the access-age date, since modification filters take hours.
pub fn format_datetime(secs: u64) -> String {
    match chrono::DateTime::from_timestamp(secs as i64, 0) {
        Some(dt) => dt
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
        None => "?".to_string(),
    }
}

/// Replaces each directory's own mtime with the newest mtime in its subtree,
/// itself included (see the module docs for why newest, not oldest).
///
/// Must run over the **complete** entry list, before display filters, for the
/// same reason as [`crate::atime::apply_rollup`]. Entries without an mtime
/// (their `lstat` failed) contribute nothing. O(entries × depth).
pub fn apply_rollup(entries: &mut [FileEntry], root: &Path) {
    let mut newest: HashMap<PathBuf, u64> = HashMap::new();

    for entry in entries.iter() {
        let Some(mtime) = entry.mtime else { continue };
        if entry.path == root {
            continue;
        }
        let mut cur = entry.path.parent();
        while let Some(parent) = cur {
            newest
                .entry(parent.to_path_buf())
                .and_modify(|v| *v = (*v).max(mtime))
                .or_insert(mtime);
            if parent == root {
                break;
            }
            cur = parent.parent();
        }
    }

    for entry in entries.iter_mut() {
        if let Some(sub) = newest.get(&entry.path) {
            entry.mtime = Some(entry.mtime.map_or(*sub, |own| own.max(*sub)));
        }
    }
}

/// Whether an entry passes `--modified-before` / `--modified-since`, given
/// their resolved cutoffs. Both bounds are applied when both are given.
///
/// `before` is exclusive and `since` inclusive, so the two partition time:
/// for the same spec, every entry passes exactly one of them.
///
/// A file whose mtime is unknown is kept, as `--older-than` keeps a file whose
/// atime is unknown: a filter should not silently hide what it cannot judge.
/// A directory without one (its stat failed and nothing beneath it was read)
/// is dropped.
pub fn passes(mtime: Option<u64>, is_dir: bool, before: Option<u64>, since: Option<u64>) -> bool {
    if before.is_none() && since.is_none() {
        return true;
    }
    match mtime {
        Some(m) => before.is_none_or(|c| m < c) && since.is_none_or(|c| m >= c),
        None => !is_dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::EntryType;

    const NOW: u64 = 1_700_000_000;

    #[test]
    fn test_parse_days_keeps_bare_numbers_and_adds_units() {
        assert_eq!(parse_days("100"), Ok(100));
        assert_eq!(parse_days(" 100d "), Ok(100));
        assert_eq!(parse_days("2w"), Ok(14));
        assert_eq!(parse_days("3m"), Ok(90));
        assert_eq!(parse_days("1y"), Ok(365));
        assert_eq!(parse_days("2Weeks"), Ok(14));
        assert!(parse_days("soon").is_err());
        assert!(parse_days("-5").is_err());
        assert!(parse_days("1.5d").is_err());
        assert!(parse_days("12h").is_err());
        assert!(parse_days("99999999999999999999").is_err());
        assert!(parse_days("99999999999999999y").is_err());
    }

    #[test]
    fn test_relative_specs_resolve_against_now() {
        let cut = |s: &str| parse_time_spec(s).unwrap().cutoff(NOW);
        assert_eq!(cut("36h"), NOW - 36 * 3600);
        assert_eq!(cut("7d"), NOW - 7 * 86_400);
        assert_eq!(cut("2w"), NOW - 14 * 86_400);
        assert_eq!(cut("3m"), NOW - 90 * 86_400);
        assert_eq!(cut("1y"), NOW - 365 * 86_400);
        assert_eq!(cut("0d"), NOW);
        // Further back than the epoch saturates rather than wrapping.
        assert_eq!(cut("1000000y"), 0);
    }

    #[test]
    fn test_bare_numbers_and_unknown_units_are_rejected() {
        let err = parse_time_spec("7").unwrap_err();
        assert!(err.contains("add a unit"), "{err}");
        assert!(parse_time_spec("7x").is_err());
        assert!(parse_time_spec("").is_err());
        assert!(parse_time_spec("yesterday").is_err());
        assert!(parse_time_spec("2025-13-01").is_err());
        assert!(parse_time_spec("2025-01-01T25:00").is_err());
    }

    #[test]
    fn test_absolute_specs() {
        let utc = parse_time_spec("2024-01-02T03:04:05Z").unwrap();
        assert_eq!(utc.cutoff(NOW), 1_704_164_645);
        let offset = parse_time_spec("2024-01-02T13:04:05+10:00").unwrap();
        assert_eq!(offset.cutoff(NOW), 1_704_164_645);

        // Local forms: compare against chrono's own local conversion, so the
        // test holds in any time zone.
        use chrono::{Local, NaiveDate, TimeZone};
        let local = |y, m, d, h, mi, s| {
            Local
                .from_local_datetime(
                    &NaiveDate::from_ymd_opt(y, m, d)
                        .unwrap()
                        .and_hms_opt(h, mi, s)
                        .unwrap(),
                )
                .earliest()
                .unwrap()
                .timestamp() as u64
        };
        let at = |s: &str| parse_time_spec(s).unwrap().cutoff(NOW);
        assert_eq!(at("2025-01-01"), local(2025, 1, 1, 0, 0, 0));
        assert_eq!(at("2025-01-01T13:30"), local(2025, 1, 1, 13, 30, 0));
        assert_eq!(at("2025-01-01 13:30:15"), local(2025, 1, 1, 13, 30, 15));
        // The spec reports itself as written.
        assert_eq!(
            parse_time_spec(" 2025-01-01 ").unwrap().as_str(),
            "2025-01-01"
        );
    }

    fn entry(path: &str, ty: EntryType, mtime: Option<u64>) -> FileEntry {
        FileEntry {
            path: PathBuf::from(path),
            size: 0,
            owner: None,
            inodes: None,
            entry_type: ty,
            atime: None,
            at_risk_bytes: None,
            link_id: None,
            mtime,
        }
    }

    #[test]
    fn test_rollup_takes_the_newest_mtime_including_the_directory_itself() {
        let mut entries = vec![
            entry("/r", EntryType::Dir, Some(10)),
            entry("/r/a", EntryType::Dir, Some(50)),
            entry("/r/a/old", EntryType::File, Some(20)),
            entry("/r/a/new", EntryType::File, Some(40)),
            entry("/r/b", EntryType::Dir, Some(5)),
            entry("/r/b/deep", EntryType::Dir, Some(6)),
            entry("/r/b/deep/f", EntryType::File, Some(70)),
            entry("/r/empty", EntryType::Dir, Some(30)),
            entry("/r/unknown", EntryType::File, None),
        ];
        apply_rollup(&mut entries, Path::new("/r"));
        let got: Vec<_> = entries.iter().map(|e| e.mtime).collect();
        assert_eq!(
            got,
            [
                Some(70), // root: newest anywhere
                Some(50), // a's own mtime beats both its files
                Some(20),
                Some(40),
                Some(70), // b: the deep file
                Some(70),
                Some(70),
                Some(30), // no children: its own value
                None,     // files are never rewritten
            ]
        );
    }

    #[test]
    fn test_before_and_since_partition_time() {
        for m in [0, 99, 100, 101] {
            let before = passes(Some(m), false, Some(100), None);
            let since = passes(Some(m), false, None, Some(100));
            assert_ne!(before, since, "mtime {m} must pass exactly one");
        }
        // Both bounds: a window.
        assert!(passes(Some(50), false, Some(100), Some(10)));
        assert!(!passes(Some(5), false, Some(100), Some(10)));
        // Unknown: files kept, directories dropped, no filter keeps all.
        assert!(passes(None, false, Some(100), None));
        assert!(!passes(None, true, Some(100), None));
        assert!(passes(None, true, None, None));
    }
}
