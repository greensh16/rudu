//! Duplicate files: `rudu dupes PATH...`.
//!
//! This is the one rudu command that reads file *contents*, so it is a
//! separate command rather than a scan option, and it reads as little as it
//! can:
//!
//! 1. A metadata walk (one `lstat` per file, as a scan does) groups regular
//!    files by size. Only sizes shared by two or more distinct inodes can hold
//!    duplicates; everything else is never opened. Hard links to one inode
//!    are one file, not duplicates.
//! 2. Candidates are hashed on their first and last 4 KiB. Files that differ
//!    there are done.
//! 3. Only files that still match are hashed in full (XXH3-128), and files
//!    with equal size and full hash are reported as duplicates.
//!
//! `--estimate` stops after step 1 and reports the most data steps 2–3 could
//! read. Files are opened with `O_NOATIME` on Linux where allowed (the file's
//! owner, or root), so checking a scratch tree does not reset the access times
//! that purge policies, and rudu's own `--show-atime`, rely on.

use crate::utils::{build_exclude_matcher, expand_exclude_patterns};
use anyhow::{Context, Result};
use humansize::{DECIMAL, format_size};
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;
use walkdir::WalkDir;
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

/// Bytes hashed from each end of a candidate in the quick pass.
pub const EDGE: u64 = 4096;
/// Read buffer for full hashes.
const BUF: usize = 1 << 20;

/// What to look for.
#[derive(Debug, Clone)]
pub struct Options {
    /// Ignore files smaller than this (never below 1: empty files are all
    /// "identical" and reclaim nothing).
    pub min_size: u64,
    pub exclude: Vec<String>,
    /// Stop after grouping by size and report what would be read.
    pub estimate: bool,
    pub progress: bool,
}

/// A set of files with identical contents.
#[derive(Debug, Clone, Serialize)]
pub struct Group {
    /// Size of each copy, in bytes (apparent size: contents, not blocks).
    pub size: u64,
    /// XXH3-128 of the contents, as hex.
    pub hash: String,
    /// Bytes freed by keeping one copy: `size × (copies − 1)`.
    pub reclaimable: u64,
    pub paths: Vec<PathBuf>,
}

/// The outcome of a run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    /// Regular files at or above the size threshold, counting each inode once.
    pub files: u64,
    /// Files sharing their size with another: the only ones opened.
    pub candidates: u64,
    /// The most a run reads from the candidates: both ends of each, then all
    /// of it.
    pub max_bytes_to_read: u64,
    /// Bytes actually read (0 with `--estimate`).
    pub bytes_read: u64,
    pub groups: Vec<Group>,
    /// Sum of the groups' reclaimable bytes.
    pub reclaimable: u64,
    /// Files that could not be read; left out of the result.
    pub errors: u64,
    pub estimate_only: bool,
}

/// A regular file found by the walk.
struct Candidate {
    path: PathBuf,
    size: u64,
}

/// Opens a file for reading without updating its access time where the
/// kernel allows it (Linux `O_NOATIME`: owner or `CAP_FOWNER` only).
fn open_quietly(path: &Path) -> std::io::Result<File> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOATIME)
            .open(path)
        {
            Err(e) if e.raw_os_error() == Some(libc::EPERM) => {}
            other => return other,
        }
    }
    File::open(path)
}

/// Hash of the first and last [`EDGE`] bytes (the whole file when it is no
/// larger than both together).
fn edge_hash(path: &Path, size: u64, read: &AtomicU64) -> std::io::Result<u64> {
    let mut f = open_quietly(path)?;
    let mut buf = Vec::with_capacity((2 * EDGE) as usize);
    if size <= 2 * EDGE {
        f.read_to_end(&mut buf)?;
    } else {
        buf.resize((2 * EDGE) as usize, 0);
        f.read_exact(&mut buf[..EDGE as usize])?;
        f.seek(SeekFrom::Start(size - EDGE))?;
        f.read_exact(&mut buf[EDGE as usize..])?;
    }
    read.fetch_add(buf.len() as u64, Relaxed);
    Ok(xxh3_64(&buf))
}

/// XXH3-128 of the whole file.
fn full_hash(path: &Path, read: &AtomicU64) -> std::io::Result<u128> {
    let mut f = open_quietly(path)?;
    let mut hasher = Xxh3::new();
    let mut buf = vec![0u8; BUF];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        read.fetch_add(n as u64, Relaxed);
    }
    Ok(hasher.digest128())
}

/// Regular files under `roots`, one path per inode, at least `min_size`.
fn walk(roots: &[PathBuf], opts: &Options, errors: &AtomicU64) -> Result<Vec<Candidate>> {
    let matcher = build_exclude_matcher(&expand_exclude_patterns(&opts.exclude))?;
    let mut paths = Vec::new();
    for root in roots {
        for entry in WalkDir::new(root)
            .follow_links(false)
            .same_file_system(true)
            .into_iter()
            .filter_entry(|e| {
                !matcher.is_match(e.path())
                    && !e
                        .path()
                        .components()
                        .any(|c| opts.exclude.iter().any(|x| c.as_os_str() == OsStr::new(x)))
            })
        {
            match entry {
                Ok(e) if e.file_type().is_file() => paths.push(e.into_path()),
                Ok(_) => {}
                Err(_) => {
                    errors.fetch_add(1, Relaxed);
                }
            }
        }
    }
    // One lstat per file, in parallel, as a scan does.
    let stats: Vec<(PathBuf, u64, (u64, u64))> = paths
        .into_par_iter()
        .filter_map(|path| match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() => Some((path, m.size(), (m.dev(), m.ino()))),
            Ok(_) => None,
            Err(_) => {
                errors.fetch_add(1, Relaxed);
                None
            }
        })
        .collect();
    let mut seen = HashSet::new();
    let min = opts.min_size.max(1);
    Ok(stats
        .into_iter()
        .filter(|(_, size, id)| *size >= min && seen.insert(*id))
        .map(|(path, size, _)| Candidate { path, size })
        .collect())
}

/// Splits `items` into groups of two or more with an equal key.
fn regroup<K: std::hash::Hash + Eq, T>(items: Vec<(K, T)>) -> Vec<Vec<T>> {
    let mut by: HashMap<K, Vec<T>> = HashMap::new();
    for (k, t) in items {
        by.entry(k).or_default().push(t);
    }
    by.into_values().filter(|g| g.len() > 1).collect()
}

fn spinner(enabled: bool, what: &str) -> ProgressBar {
    if !enabled {
        return ProgressBar::hidden();
    }
    let pb = ProgressBar::new_spinner();
    if let Ok(style) = ProgressStyle::default_spinner()
        .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
        .template(&format!("{{spinner}} {what} {{msg}} [{{elapsed}}]"))
    {
        pb.set_style(style);
    }
    pb.enable_steady_tick(Duration::from_millis(100));
    pb
}

/// Finds duplicate files under `roots`.
pub fn run(roots: &[PathBuf], opts: &Options) -> Result<Report> {
    let errors = AtomicU64::new(0);
    let read = AtomicU64::new(0);

    let pb = spinner(opts.progress, "Listing files…");
    let files = walk(roots, opts, &errors)?;
    pb.finish_and_clear();

    let mut report = Report {
        files: files.len() as u64,
        estimate_only: opts.estimate,
        ..Report::default()
    };
    let by_size = regroup(files.into_iter().map(|c| (c.size, c)).collect());
    report.candidates = by_size.iter().map(|g| g.len() as u64).sum();
    // At worst every candidate's ends are read, then all of it.
    report.max_bytes_to_read = by_size
        .iter()
        .flatten()
        .map(|c| c.size + c.size.min(2 * EDGE))
        .sum();
    if opts.estimate {
        report.errors = errors.load(Relaxed);
        return Ok(report);
    }

    // Quick pass: both ends of each candidate.
    let pb = spinner(opts.progress, "Comparing file ends…");
    let edges: Vec<((u64, u64), Candidate)> = by_size
        .into_par_iter()
        .flatten()
        .filter_map(|c| match edge_hash(&c.path, c.size, &read) {
            Ok(h) => Some(((c.size, h), c)),
            Err(_) => {
                errors.fetch_add(1, Relaxed);
                None
            }
        })
        .collect();
    pb.finish_and_clear();

    // Full pass, only where the ends matched. (A file of 8 KiB or less was
    // read whole by the quick pass; reading it again is cheap.)
    let pb = spinner(opts.progress, "Hashing matching files…");
    let full: Vec<((u64, u128), Candidate)> = regroup(edges)
        .into_par_iter()
        .flatten()
        .filter_map(|c| match full_hash(&c.path, &read) {
            Ok(h) => Some(((c.size, h), c)),
            Err(_) => {
                errors.fetch_add(1, Relaxed);
                None
            }
        })
        .collect();
    pb.finish_and_clear();

    let mut by_hash: HashMap<(u64, u128), Vec<Candidate>> = HashMap::new();
    for (k, c) in full {
        by_hash.entry(k).or_default().push(c);
    }
    let mut groups: Vec<Group> = by_hash
        .into_iter()
        .filter(|(_, g)| g.len() > 1)
        .map(|((size, hash), g)| {
            let mut paths: Vec<PathBuf> = g.into_iter().map(|c| c.path).collect();
            paths.sort();
            Group {
                size,
                hash: format!("{hash:032x}"),
                reclaimable: size * (paths.len() as u64 - 1),
                paths,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.reclaimable
            .cmp(&a.reclaimable)
            .then_with(|| a.paths.cmp(&b.paths))
    });

    report.reclaimable = groups.iter().map(|g| g.reclaimable).sum();
    report.groups = groups;
    report.bytes_read = read.load(Relaxed);
    report.errors = errors.load(Relaxed);
    Ok(report)
}

/// The stderr summary line(s).
pub fn render_summary(r: &Report) -> String {
    let size = |n| format_size(n, DECIMAL);
    if r.estimate_only {
        return format!(
            "{} files, {} sharing a size with another: at most {} would be read \
             (usually far less: most differ in their first or last 4 KiB).\n",
            r.files,
            r.candidates,
            size(r.max_bytes_to_read)
        );
    }
    let mut out = format!(
        "{} files, {} candidates, {} read: {} duplicate {}, {} reclaimable.\n",
        r.files,
        r.candidates,
        size(r.bytes_read),
        r.groups.len(),
        if r.groups.len() == 1 { "set" } else { "sets" },
        size(r.reclaimable)
    );
    if r.errors > 0 {
        out.push_str(&format!(
            "Warning: {} entries could not be read and were left out.\n",
            r.errors
        ));
    }
    out
}

/// Writes the groups as a table (to a terminal), CSV, or JSON.
pub fn write(
    r: &Report,
    format: crate::cli::OutputFormat,
    limit: usize,
    out: &mut impl std::io::Write,
) -> Result<()> {
    use crate::cli::OutputFormat;
    let groups = if limit == 0 {
        &r.groups[..]
    } else {
        &r.groups[..r.groups.len().min(limit)]
    };
    match format {
        OutputFormat::Table => {
            for g in groups {
                writeln!(
                    out,
                    "{} copies × {} = {} reclaimable",
                    g.paths.len(),
                    format_size(g.size, DECIMAL),
                    format_size(g.reclaimable, DECIMAL)
                )?;
                for p in &g.paths {
                    writeln!(out, "  {}", p.display())?;
                }
                writeln!(out)?;
            }
            if groups.len() < r.groups.len() {
                writeln!(
                    out,
                    "… {} more sets (--limit 0 shows all)",
                    r.groups.len() - groups.len()
                )?;
            }
        }
        OutputFormat::Csv => {
            #[derive(Serialize)]
            struct Row<'a> {
                set: usize,
                size_bytes: u64,
                hash: &'a str,
                path: String,
            }
            let mut w = csv::Writer::from_writer(out);
            for (i, g) in groups.iter().enumerate() {
                for p in &g.paths {
                    w.serialize(Row {
                        set: i + 1,
                        size_bytes: g.size,
                        hash: &g.hash,
                        path: p.display().to_string(),
                    })?;
                }
            }
            w.flush()?;
        }
        OutputFormat::Json => {
            #[derive(Serialize)]
            struct Doc<'a> {
                #[serde(flatten)]
                report: &'a Report,
            }
            let mut shown = r.clone();
            shown.groups = groups.to_vec();
            serde_json::to_writer(&mut *out, &Doc { report: &shown }).context("writing JSON")?;
            writeln!(out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn opts() -> Options {
        Options {
            min_size: 1,
            exclude: vec![],
            estimate: false,
            progress: false,
        }
    }

    #[test]
    fn finds_duplicates_and_ignores_lookalikes_and_hard_links() {
        let tmp = tempfile::TempDir::new().unwrap();
        let r = tmp.path();
        let big: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(r.join("a"), &big).unwrap();
        fs::create_dir(r.join("sub")).unwrap();
        fs::write(r.join("sub/a-copy"), &big).unwrap();
        // Same size, same first and last 4 KiB, different middle: only the
        // full hash tells it apart.
        let mut lookalike = big.clone();
        lookalike[10_000] ^= 0xff;
        fs::write(r.join("lookalike"), &lookalike).unwrap();
        // A hard link is the same file, not a duplicate.
        fs::hard_link(r.join("a"), r.join("a-link")).unwrap();
        // Small duplicates, and empty files (never reported).
        fs::write(r.join("s1"), b"hello").unwrap();
        fs::write(r.join("s2"), b"hello").unwrap();
        fs::write(r.join("e1"), b"").unwrap();
        fs::write(r.join("e2"), b"").unwrap();

        let rep = run(&[r.to_path_buf()], &opts()).unwrap();
        assert_eq!(rep.groups.len(), 2, "{:#?}", rep.groups);
        let g = &rep.groups[0];
        assert_eq!(g.size, 20_000);
        assert_eq!(g.paths.len(), 2);
        assert!(g.paths.iter().any(|p| p.ends_with("sub/a-copy")));
        assert!(!g.paths.iter().any(|p| p.ends_with("lookalike")));
        assert_eq!(rep.groups[1].size, 5);
        assert_eq!(rep.reclaimable, 20_005);
        // Hard links collapse to one file; empty files are below the minimum.
        assert_eq!(rep.files, 5);
    }

    #[test]
    fn estimate_reads_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        fs::write(tmp.path().join("x"), b"same").unwrap();
        fs::write(tmp.path().join("y"), b"same").unwrap();
        fs::write(tmp.path().join("z"), b"other size").unwrap();
        let rep = run(
            &[tmp.path().to_path_buf()],
            &Options {
                estimate: true,
                ..opts()
            },
        )
        .unwrap();
        assert_eq!((rep.candidates, rep.max_bytes_to_read), (2, 16));
        assert_eq!(rep.bytes_read, 0);
        assert!(rep.groups.is_empty());
    }

    #[test]
    fn min_size_and_exclude() {
        let tmp = tempfile::TempDir::new().unwrap();
        let r = tmp.path();
        fs::create_dir(r.join("skip")).unwrap();
        for p in ["a", "b", "skip/c"] {
            fs::write(r.join(p), vec![7u8; 100]).unwrap();
        }
        let rep = run(
            &[r.to_path_buf()],
            &Options {
                exclude: vec!["skip".into()],
                ..opts()
            },
        )
        .unwrap();
        assert_eq!(rep.groups[0].paths.len(), 2);
        let rep = run(
            &[r.to_path_buf()],
            &Options {
                min_size: 101,
                ..opts()
            },
        )
        .unwrap();
        assert!(rep.groups.is_empty());
    }
}
