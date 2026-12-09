//! Comparing two scans: `rudu diff OLD.json NEW.json`, and `--compare` on a
//! scan.
//!
//! Each side is a `--format json` document (or, for `--compare`, the scan
//! just run). Rows are matched by path *relative to each scan's root*, so a
//! tree scanned through a different mount point or working directory still
//! lines up. Each path present in either scan is reported as `new`, `gone`,
//! `grew` or `shrank` (unchanged paths are left out), largest change first.
//!
//! Only rows that were written are compared: a scan saved with `--depth 2`
//! can only be compared to depth 2. Scans taken with `--count-only` compare
//! inode counts instead of bytes.
//!
//! This is how rudu answers "what changed?" on Lustre and NFS, where a
//! filesystem watcher sees nothing written from other nodes: save a JSON scan
//! from cron or a weekly batch job, and diff it with the next one.

use crate::cli::{DiffArgs, OutputFormat};
use crate::data::{EntryType, FileEntry};
use anyhow::{Context, Result, bail};
use humansize::{DECIMAL, format_size};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What is compared: bytes, or inode counts for `--count-only` scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Bytes,
    Inodes,
}

/// One row of a scan, as the diff needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub entry_type: EntryType,
    pub size: Option<u64>,
    pub inodes: Option<u64>,
    pub owner: Option<String>,
}

/// One side of a comparison.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Where it came from: a file name, or "this scan".
    pub label: String,
    pub root: String,
    pub generated: Option<String>,
    pub count_only: bool,
    /// The scan's `--depth`: deeper rows were never written.
    pub depth: Option<usize>,
    /// Whether FILE rows were written (`--show-files`).
    pub show_files: bool,
    /// Display filters other than depth that hid rows (`--min-size`, …), by
    /// flag name, for a warning: a hidden row looks gone or new.
    pub filtered_by: Vec<&'static str>,
    /// Rows by path relative to `root` (`""` for the root itself).
    pub rows: HashMap<String, Row>,
}

#[derive(Deserialize)]
struct DocIn {
    scan_info: InfoIn,
    entries: Vec<EntryIn>,
}

#[derive(Deserialize)]
struct InfoIn {
    root: String,
    #[serde(default)]
    generated: Option<String>,
    #[serde(default)]
    count_only: bool,
    #[serde(default)]
    filters: Option<FiltersIn>,
}

#[derive(Deserialize)]
struct FiltersIn {
    #[serde(default)]
    depth: Option<usize>,
    #[serde(default = "yes")]
    show_files: bool,
    #[serde(default)]
    min_size: Option<u64>,
    #[serde(default)]
    max_size: Option<u64>,
    #[serde(default)]
    older_than: Option<u64>,
    #[serde(default)]
    modified_before: Option<serde_json::Value>,
    #[serde(default)]
    modified_since: Option<serde_json::Value>,
}

fn yes() -> bool {
    true
}

/// Names of the row-hiding filters that were set, other than depth.
fn hiding_filters(
    min_size: bool,
    max_size: bool,
    older_than: bool,
    modified_before: bool,
    modified_since: bool,
) -> Vec<&'static str> {
    [
        (min_size, "--min-size"),
        (max_size, "--max-size"),
        (older_than, "--older-than"),
        (modified_before, "--modified-before"),
        (modified_since, "--modified-since"),
    ]
    .into_iter()
    .filter_map(|(set, name)| set.then_some(name))
    .collect()
}

#[derive(Deserialize)]
struct EntryIn {
    entry_type: String,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    owner: Option<String>,
    path: String,
    #[serde(default)]
    inodes: Option<u64>,
}

/// `path` relative to `root`, as a string with `/` separators.
fn relative(root: &str, path: &str) -> String {
    let rel = Path::new(path)
        .strip_prefix(root)
        .unwrap_or(Path::new(path));
    rel.display().to_string()
}

impl Snapshot {
    /// Reads a `rudu --format json` document.
    pub fn load(path: &Path) -> Result<Self> {
        let file =
            std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let doc: DocIn =
            serde_json::from_reader(std::io::BufReader::new(file)).with_context(|| {
                format!(
                    "{} is not a rudu JSON scan (write one with --format json)",
                    path.display()
                )
            })?;
        let rows = doc
            .entries
            .into_iter()
            .map(|e| {
                let row = Row {
                    entry_type: if e.entry_type == "DIR" {
                        EntryType::Dir
                    } else {
                        EntryType::File
                    },
                    size: e.size_bytes,
                    inodes: e.inodes,
                    owner: e.owner,
                };
                (relative(&doc.scan_info.root, &e.path), row)
            })
            .collect();
        let f = doc.scan_info.filters;
        Ok(Snapshot {
            label: path.display().to_string(),
            root: doc.scan_info.root,
            generated: doc.scan_info.generated,
            count_only: doc.scan_info.count_only,
            depth: f.as_ref().and_then(|f| f.depth),
            show_files: f.as_ref().is_none_or(|f| f.show_files),
            filtered_by: f.as_ref().map_or_else(Vec::new, |f| {
                hiding_filters(
                    f.min_size.is_some(),
                    f.max_size.is_some(),
                    f.older_than.is_some(),
                    f.modified_before.as_ref().is_some_and(|v| !v.is_null()),
                    f.modified_since.as_ref().is_some_and(|v| !v.is_null()),
                )
            }),
            rows,
        })
    }

    /// The scan just run, from its displayed rows (`--compare`).
    pub fn from_entries(
        entries: &[FileEntry],
        args: &crate::cli::Args,
        generated: Option<String>,
    ) -> Self {
        let root = args.path.as_path();
        let count_only = args.count_only;
        let root_s = root.display().to_string();
        let rows = entries
            .iter()
            .map(|e| {
                (
                    relative(&root_s, &e.path.display().to_string()),
                    Row {
                        entry_type: e.entry_type,
                        size: (!count_only).then_some(e.size),
                        inodes: e.inodes,
                        owner: e.owner.clone(),
                    },
                )
            })
            .collect();
        Snapshot {
            label: "this scan".to_string(),
            root: root_s,
            generated,
            count_only,
            depth: args.depth,
            show_files: args.show_files,
            filtered_by: hiding_filters(
                args.min_size.is_some(),
                args.max_size.is_some(),
                args.older_than.is_some(),
                args.modified_before.is_some(),
                args.modified_since.is_some(),
            ),
            rows,
        }
    }

    fn value(&self, row: &Row, metric: Metric) -> Option<u64> {
        match metric {
            Metric::Bytes => row.size,
            Metric::Inodes => row.inodes,
        }
    }
}

/// How a path changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    New,
    Gone,
    Grew,
    Shrank,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Gone => "gone",
            Status::Grew => "grew",
            Status::Shrank => "shrank",
        }
    }
}

/// One changed path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    /// Relative to the scan root; `""` is the root.
    pub path: String,
    pub entry_type: &'static str,
    pub status: Status,
    pub old: Option<u64>,
    pub new: Option<u64>,
    /// `new - old`, with a missing side counted as 0.
    pub change: i64,
}

/// A per-owner total in each scan.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OwnerChange {
    pub owner: String,
    pub old: u64,
    pub new: u64,
    pub change: i64,
}

/// The comparison, before display limits.
#[derive(Debug, Clone, Serialize)]
pub struct Diff {
    pub metric: Metric,
    /// The roots' values, when both scans wrote a row for the root.
    pub total_old: Option<u64>,
    pub total_new: Option<u64>,
    pub changes: Vec<Change>,
    /// Totals over each scan's FILE rows by owner; empty unless both scans
    /// listed files with owners.
    pub owners: Vec<OwnerChange>,
}

fn signed(n: Option<u64>) -> i64 {
    n.map_or(0, |v| i64::try_from(v).unwrap_or(i64::MAX))
}

/// Compares two snapshots.
pub fn compare(old: &Snapshot, new: &Snapshot) -> Result<Diff> {
    let metric = match (old.count_only, new.count_only) {
        (false, false) => Metric::Bytes,
        (true, true) => Metric::Inodes,
        _ => bail!(
            "cannot compare a --count-only scan with a full one: one has only inode \
             counts, the other sizes"
        ),
    };

    // Only rows both scans could have written are compared: a row the other
    // scan's --depth or --show-files false left out is not "gone" or "new".
    let depth = match (old.depth, new.depth) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let files = old.show_files && new.show_files;
    let comparable = |path: &str, row: &Row| {
        (files || row.entry_type == EntryType::Dir)
            && depth.is_none_or(|d| path.is_empty() || Path::new(path).components().count() <= d)
    };

    let mut changes = Vec::new();
    for (path, row) in new.rows.iter().filter(|(p, r)| comparable(p, r)) {
        let after = new.value(row, metric);
        let before = old.rows.get(path).and_then(|r| old.value(r, metric));
        let status = match (old.rows.contains_key(path), before, after) {
            (false, _, _) => Status::New,
            (true, Some(b), Some(a)) if a > b => Status::Grew,
            (true, Some(b), Some(a)) if a < b => Status::Shrank,
            _ => continue,
        };
        changes.push(Change {
            path: path.clone(),
            entry_type: row.entry_type.as_str(),
            status,
            old: before,
            new: after,
            change: signed(after) - signed(before),
        });
    }
    for (path, row) in old.rows.iter().filter(|(p, r)| comparable(p, r)) {
        if !new.rows.contains_key(path) {
            let before = old.value(row, metric);
            changes.push(Change {
                path: path.clone(),
                entry_type: row.entry_type.as_str(),
                status: Status::Gone,
                old: before,
                new: None,
                change: -signed(before),
            });
        }
    }
    // Largest change first; ties by path, so output is stable.
    changes.sort_by(|a, b| {
        b.change
            .unsigned_abs()
            .cmp(&a.change.unsigned_abs())
            .then_with(|| a.path.cmp(&b.path))
    });

    let root_value = |s: &Snapshot| s.rows.get("").and_then(|r| s.value(r, metric));
    Ok(Diff {
        metric,
        total_old: root_value(old),
        total_new: root_value(new),
        changes,
        owners: owner_changes(old, new),
    })
}

/// Bytes per owner over FILE rows, when both scans have them.
fn owner_changes(old: &Snapshot, new: &Snapshot) -> Vec<OwnerChange> {
    let totals = |s: &Snapshot| {
        let mut by: BTreeMap<String, u64> = BTreeMap::new();
        for row in s.rows.values() {
            if row.entry_type == EntryType::File
                && let (Some(owner), Some(size)) = (&row.owner, row.size)
            {
                *by.entry(owner.clone()).or_default() += size;
            }
        }
        by
    };
    let (a, b) = (totals(old), totals(new));
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut owners: Vec<OwnerChange> = a
        .keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|owner| {
            let old = a.get(owner).copied().unwrap_or(0);
            let new = b.get(owner).copied().unwrap_or(0);
            OwnerChange {
                owner: owner.clone(),
                old,
                new,
                change: signed(Some(new)) - signed(Some(old)),
            }
        })
        .filter(|o| o.change != 0)
        .collect();
    owners.sort_by_key(|o| std::cmp::Reverse(o.change.unsigned_abs()));
    owners
}

/// Display options shared by `rudu diff` and `--compare`.
#[derive(Debug, Clone)]
pub struct View {
    pub min_change: u64,
    /// At most this many changes; 0 for all.
    pub limit: usize,
    pub depth: Option<usize>,
    pub format: OutputFormat,
    pub output: Option<PathBuf>,
}

impl View {
    pub fn from_args(d: &DiffArgs) -> Result<Self> {
        Ok(View {
            min_change: d.min_change.unwrap_or(0),
            limit: d.limit,
            depth: d.depth,
            format: match (d.format, &d.output) {
                (Some(OutputFormat::Table), Some(_)) => bail!(
                    "--format table writes to the terminal; use --format csv or \
                     --format json with --output"
                ),
                (Some(f), _) => f,
                (None, Some(p)) if p.extension().is_some_and(|e| e == "json") => OutputFormat::Json,
                (None, Some(_)) => OutputFormat::Csv,
                (None, None) => OutputFormat::Table,
            },
            output: d.output.clone(),
        })
    }

    /// The changes this view shows, in order.
    fn select<'a>(&self, diff: &'a Diff) -> (Vec<&'a Change>, usize) {
        let matching: Vec<&Change> = diff
            .changes
            .iter()
            .filter(|c| c.change.unsigned_abs() >= self.min_change.max(1))
            .filter(|c| {
                self.depth.is_none_or(|d| {
                    c.path.is_empty() || Path::new(&c.path).components().count() <= d
                })
            })
            .collect();
        let total = matching.len();
        let shown = if self.limit == 0 {
            matching
        } else {
            matching.into_iter().take(self.limit).collect()
        };
        (shown, total)
    }
}

fn amount(metric: Metric, n: u64) -> String {
    match metric {
        Metric::Bytes => format_size(n, DECIMAL),
        Metric::Inodes => crate::progress::describe_count(n),
    }
}

fn signed_amount(metric: Metric, n: i64) -> String {
    let sign = if n < 0 { "-" } else { "+" };
    format!("{}{}", sign, amount(metric, n.unsigned_abs()))
}

/// Writes the comparison in the view's format.
pub fn render(old: &Snapshot, new: &Snapshot, diff: &Diff, view: &View) -> Result<()> {
    for s in [old, new] {
        if !s.filtered_by.is_empty() {
            eprintln!(
                "Warning: {} was filtered with {}; rows it hid show as new or gone.",
                s.label,
                s.filtered_by.join(", ")
            );
        }
    }
    let (shown, matching) = view.select(diff);
    let sink: Box<dyn Write> = match &view.output {
        Some(p) => {
            Box::new(std::fs::File::create(p).with_context(|| format!("creating {}", p.display()))?)
        }
        None => Box::new(std::io::stdout().lock()),
    };
    let mut out = std::io::BufWriter::new(sink);
    match view.format {
        OutputFormat::Table => render_table(&mut out, old, new, diff, &shown, matching)?,
        OutputFormat::Csv => {
            let mut w = csv::Writer::from_writer(&mut out);
            for c in &shown {
                w.serialize(c)?;
            }
            w.flush()?;
        }
        OutputFormat::Json => {
            #[derive(Serialize)]
            struct Side<'a> {
                source: &'a str,
                root: &'a str,
                generated: Option<&'a str>,
                total: Option<u64>,
            }
            #[derive(Serialize)]
            struct Doc<'a> {
                metric: Metric,
                old: Side<'a>,
                new: Side<'a>,
                changes_total: usize,
                changes: &'a [&'a Change],
                owners: &'a [OwnerChange],
            }
            serde_json::to_writer(
                &mut out,
                &Doc {
                    metric: diff.metric,
                    old: Side {
                        source: &old.label,
                        root: &old.root,
                        generated: old.generated.as_deref(),
                        total: diff.total_old,
                    },
                    new: Side {
                        source: &new.label,
                        root: &new.root,
                        generated: new.generated.as_deref(),
                        total: diff.total_new,
                    },
                    changes_total: matching,
                    changes: &shown,
                    owners: &diff.owners,
                },
            )?;
            writeln!(out)?;
        }
    }
    out.flush()?;
    if let Some(p) = &view.output {
        eprintln!("Comparison written to: {}", p.display());
    }
    Ok(())
}

fn render_table(
    out: &mut impl Write,
    old: &Snapshot,
    new: &Snapshot,
    diff: &Diff,
    shown: &[&Change],
    matching: usize,
) -> Result<()> {
    let m = diff.metric;
    let when = |s: &Snapshot| {
        s.generated
            .as_deref()
            .and_then(|g| chrono::DateTime::parse_from_rfc3339(g).ok())
            .map(|t| {
                format!(
                    " ({})",
                    t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
                )
            })
            .unwrap_or_default()
    };
    writeln!(out, "Old: {}{}", old.label, when(old))?;
    writeln!(out, "New: {}{}", new.label, when(new))?;
    if let (Some(a), Some(b)) = (diff.total_old, diff.total_new) {
        writeln!(
            out,
            "Total: {} -> {} ({})",
            amount(m, a),
            amount(m, b),
            signed_amount(m, signed(Some(b)) - signed(Some(a)))
        )?;
    }
    writeln!(out)?;
    if shown.is_empty() {
        writeln!(out, "No changes.")?;
        return Ok(());
    }
    writeln!(
        out,
        "       {:<12} {:<12} {:<12} {:<7} PATH",
        "CHANGE", "OLD", "NEW", "STATUS"
    )?;
    for c in shown {
        let side = |v: Option<u64>| v.map_or_else(|| "-".to_string(), |n| amount(m, n));
        writeln!(
            out,
            "[{}]{} {:<12} {:<12} {:<12} {:<7} {}",
            c.entry_type,
            if c.entry_type == "DIR" { " " } else { "" },
            signed_amount(m, c.change),
            side(c.old),
            side(c.new),
            c.status.as_str(),
            if c.path.is_empty() { "." } else { &c.path }
        )?;
    }
    if matching > shown.len() {
        writeln!(
            out,
            "… {} more (--limit 0 shows all)",
            matching - shown.len()
        )?;
    }
    if !diff.owners.is_empty() {
        writeln!(out)?;
        writeln!(out, "By owner (files listed in both scans):")?;
        for o in diff.owners.iter().take(20) {
            writeln!(
                out,
                "  {:<16} {:<12} {} -> {}",
                o.owner,
                signed_amount(m, o.change),
                amount(m, o.old),
                amount(m, o.new)
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(root: &str, rows: &[(&str, &str, u64, Option<&str>)]) -> Snapshot {
        Snapshot {
            label: root.to_string(),
            root: root.to_string(),
            generated: None,
            count_only: false,
            depth: None,
            show_files: true,
            filtered_by: Vec::new(),
            rows: rows
                .iter()
                .map(|(p, t, size, owner)| {
                    (
                        p.to_string(),
                        Row {
                            entry_type: if *t == "DIR" {
                                EntryType::Dir
                            } else {
                                EntryType::File
                            },
                            size: Some(*size),
                            inodes: None,
                            owner: owner.map(String::from),
                        },
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn classifies_and_orders_changes() {
        let old = snap(
            "/a",
            &[
                ("", "DIR", 100, None),
                ("x", "FILE", 10, Some("ann")),
                ("y", "FILE", 50, Some("bob")),
                ("gone", "FILE", 40, Some("bob")),
            ],
        );
        let new = snap(
            "/b",
            &[
                ("", "DIR", 160, None),
                ("x", "FILE", 10, Some("ann")),
                ("y", "FILE", 20, Some("bob")),
                ("new", "FILE", 130, Some("ann")),
            ],
        );
        let d = compare(&old, &new).unwrap();
        let got: Vec<(&str, Status, i64)> = d
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.status, c.change))
            .collect();
        assert_eq!(
            got,
            [
                ("new", Status::New, 130),
                ("", Status::Grew, 60),
                ("gone", Status::Gone, -40),
                ("y", Status::Shrank, -30),
            ]
        );
        assert_eq!((d.total_old, d.total_new), (Some(100), Some(160)));
        let owners: Vec<(&str, i64)> = d
            .owners
            .iter()
            .map(|o| (o.owner.as_str(), o.change))
            .collect();
        assert_eq!(owners, [("ann", 130), ("bob", -70)]);
    }

    #[test]
    fn view_limits_min_change_and_depth() {
        let old = snap("/r", &[("a/b/c", "FILE", 1, None), ("a", "DIR", 1, None)]);
        let new = snap(
            "/r",
            &[("a/b/c", "FILE", 1000, None), ("a", "DIR", 5, None)],
        );
        let d = compare(&old, &new).unwrap();
        let view = |min_change, limit, depth| View {
            min_change,
            limit,
            depth,
            format: OutputFormat::Table,
            output: None,
        };
        let paths =
            |v: View| -> Vec<String> { v.select(&d).0.iter().map(|c| c.path.clone()).collect() };
        assert_eq!(paths(view(0, 0, None)), ["a/b/c", "a"]);
        assert_eq!(paths(view(100, 0, None)), ["a/b/c"]);
        assert_eq!(paths(view(0, 1, None)), ["a/b/c"]);
        assert_eq!(paths(view(0, 0, Some(1))), ["a"]);
        assert_eq!(view(0, 1, None).select(&d).1, 2);
    }

    #[test]
    fn count_only_scans_compare_inodes_and_refuse_mixing() {
        let mut old = snap("/r", &[("", "DIR", 0, None)]);
        let mut new = old.clone();
        old.count_only = true;
        old.rows.get_mut("").unwrap().inodes = Some(10);
        assert!(compare(&old, &new).is_err());
        new.count_only = true;
        new.rows.get_mut("").unwrap().inodes = Some(25);
        let d = compare(&old, &new).unwrap();
        assert_eq!(d.metric, Metric::Inodes);
        assert_eq!(d.changes[0].change, 15);
    }

    #[test]
    fn rows_beyond_either_scans_depth_or_files_are_not_compared() {
        let mut old = snap(
            "/r",
            &[
                ("a", "DIR", 1, None),
                ("a/x", "FILE", 1, None),
                ("f", "FILE", 1, None),
            ],
        );
        let mut new = snap("/r", &[("a", "DIR", 1, None)]);
        new.depth = Some(1);
        let paths = |d: &Diff| d.changes.iter().map(|c| c.path.clone()).collect::<Vec<_>>();
        // a/x is below the new scan's depth: not "gone". f is not.
        assert_eq!(paths(&compare(&old, &new).unwrap()), ["f"]);
        // Neither is f once one scan hid files.
        old.show_files = false;
        assert!(compare(&old, &new).unwrap().changes.is_empty());
    }

    #[test]
    fn relative_paths_strip_the_root() {
        assert_eq!(relative("/scratch/ab12", "/scratch/ab12/x/y"), "x/y");
        assert_eq!(relative("/scratch/ab12", "/scratch/ab12"), "");
        assert_eq!(relative("/other", "/scratch/x"), "/scratch/x");
    }
}
