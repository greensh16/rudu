//! CSV output formatter for file system scan results.
//!
//! This module provides functionality to export file system scan results
//! to CSV format for further processing or analysis.

use crate::atime::{age_days, format_date};
use crate::cli::{Args, CsvEntry};
use crate::data::FileEntry;
use crate::mtime::format_datetime;
use anyhow::Result;
use csv::Writer;
use humansize::{DECIMAL, format_size};
use std::fs::File;
use std::io;

/// Converts one entry to the canonical output row.
///
/// Shared by the CSV and JSON renderers so the two formats can never disagree
/// on a field. The access-age fields are `None` unless `--show-atime` was given,
/// and the modification-time fields unless `--show-mtime` was.
pub fn row(entry: &FileEntry, args: &Args, now: u64) -> CsvEntry {
    let atime = if args.show_atime { entry.atime } else { None };
    let mtime = if args.show_mtime { entry.mtime } else { None };
    CsvEntry {
        entry_type: entry.entry_type.as_str().to_string(),
        size_bytes: (!args.count_only).then_some(entry.size),
        size_human: (!args.count_only).then(|| format_size(entry.size, DECIMAL)),
        owner: entry.owner.clone(),
        path: entry.path.display().to_string(),
        inodes: entry.inodes,
        atime: atime.map(format_date),
        atime_unix: atime,
        age_days: atime.map(|at| age_days(at, now)),
        at_risk_bytes: if args.show_atime {
            entry.at_risk_bytes
        } else {
            None
        },
        mtime: mtime.map(format_datetime),
        mtime_unix: mtime,
    }
}

/// Renders file entries to CSV format.
///
/// Converts each `FileEntry` to the canonical `CsvEntry` schema (which includes
/// a human-readable size column) so that CSV output is consistent regardless of
/// whether it is written to a file or stdout.
///
/// # Arguments
/// * `entries` - A slice of already-filtered and sorted file entries to render
/// * `args` - Command line arguments that control output formatting
/// * `now` - Wall-clock reference for access-age arithmetic
///
/// The access-age columns are emitted as `None` (empty CSV cells) unless
/// `--show-atime` was given, and the two modification-time columns unless
/// `--show-mtime` was, so the schema never changes shape between runs.
///
/// # Returns
/// * `Result<()>` - Ok if rendering succeeded, Err if there was an issue
pub fn render(entries: &[FileEntry], args: &Args, now: u64) -> Result<()> {
    let writer: Box<dyn io::Write> = if let Some(output_file) = &args.output {
        Box::new(File::create(output_file)?)
    } else {
        Box::new(io::stdout())
    };

    let mut csv_writer = Writer::from_writer(writer);

    for entry in entries {
        csv_writer.serialize(row(entry, args, now))?;
    }

    csv_writer.flush()?;

    if let Some(output_file) = &args.output {
        eprintln!("CSV output written to: {}", output_file.display());
    }

    Ok(())
}
