//! Space by file type, judged by extension (`--types`, and the `--report`
//! page).
//!
//! The type is the file name's extension, lower-cased, with compressed
//! tarballs kept whole (`tar.gz`, not `gz`). Nothing is opened: content
//! sniffing would read every file, which a metadata scan never does. Files
//! without an extension are grouped as `(none)`. Bytes are disk usage over
//! leaves, with hard-linked inodes counted once, as in the totals.

use crate::data::{EntryType, FileEntry};
use humansize::{DECIMAL, format_size};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The label for files with no extension.
pub const NO_EXTENSION: &str = "(none)";
/// The label for the types beyond the top N.
pub const OTHER: &str = "(other)";
/// Second extensions kept together with a preceding `.tar`.
const COMPRESSED: &[&str] = &["gz", "bz2", "xz", "zst", "lz4", "z"];

/// Totals for one type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypeTotals {
    /// Extension without the dot (`nc`, `tar.gz`), or [`NO_EXTENSION`] or
    /// [`OTHER`].
    pub ext: String,
    pub files: u64,
    pub bytes: u64,
}

/// The type label of a path.
pub fn extension_of(path: &Path) -> String {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return NO_EXTENSION.to_string();
    };
    // A leading dot is a hidden file's name, not an extension (`.bashrc`).
    let trimmed = name.trim_start_matches('.');
    let parts: Vec<&str> = trimmed.rsplitn(3, '.').collect();
    match parts.as_slice() {
        [ext, tar, _]
            if tar.eq_ignore_ascii_case("tar")
                && COMPRESSED.contains(&ext.to_ascii_lowercase().as_str()) =>
        {
            format!("tar.{}", ext.to_ascii_lowercase())
        }
        [ext, _, ..] if !ext.is_empty() && ext.len() <= 16 => ext.to_ascii_lowercase(),
        _ => NO_EXTENSION.to_string(),
    }
}

/// Accumulates totals by type over one or more entry lists.
#[derive(Debug, Clone, Default)]
pub struct Breakdown {
    by_type: HashMap<String, (u64, u64)>,
    seen_links: HashSet<(u64, u64)>,
}

impl Breakdown {
    /// Adds one leaf. Directories, and further links to an inode already
    /// added, are ignored.
    pub fn add(&mut self, entry: &FileEntry) {
        if entry.entry_type != EntryType::File {
            return;
        }
        if let Some(id) = entry.link_id
            && !self.seen_links.insert(id)
        {
            return;
        }
        self.add_counted(entry);
    }

    /// Adds a leaf the caller has already deduplicated by hard link (the
    /// report does, across all its sources).
    pub fn add_counted(&mut self, entry: &FileEntry) {
        let t = self.by_type.entry(extension_of(&entry.path)).or_default();
        t.0 += 1;
        t.1 += entry.size;
    }

    /// Adds every leaf of a list.
    pub fn add_all(&mut self, entries: &[FileEntry]) {
        for e in entries {
            self.add(e);
        }
    }

    /// The `n` largest types by bytes, then the rest together as [`OTHER`].
    pub fn top(&self, n: usize) -> Vec<TypeTotals> {
        let mut all: Vec<TypeTotals> = self
            .by_type
            .iter()
            .map(|(ext, &(files, bytes))| TypeTotals {
                ext: ext.clone(),
                files,
                bytes,
            })
            .collect();
        all.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.ext.cmp(&b.ext)));
        if all.len() > n {
            let rest = all.split_off(n);
            all.push(TypeTotals {
                ext: OTHER.to_string(),
                files: rest.iter().map(|t| t.files).sum(),
                bytes: rest.iter().map(|t| t.bytes).sum(),
            });
        }
        all
    }
}

/// How many types `--types` lists before grouping the rest.
pub const SUMMARY_TYPES: usize = 15;

/// The stderr table for `--types`.
pub fn render_summary(types: &[TypeTotals]) -> String {
    let total: u64 = types.iter().map(|t| t.bytes).sum();
    let mut out = String::from("\nSpace by file type (extension):\n");
    for t in types {
        let pct = if total > 0 {
            t.bytes as f64 * 100.0 / total as f64
        } else {
            0.0
        };
        out.push_str(&format!(
            "  {:<12} {:>12} {:>5.1}%  {:>10} files\n",
            t.ext,
            format_size(t.bytes, DECIMAL),
            pct,
            crate::progress::describe_count(t.files)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn extensions() {
        let e = |p: &str| extension_of(Path::new(p));
        assert_eq!(e("/d/run.NC"), "nc");
        assert_eq!(e("/d/data.tar.gz"), "tar.gz");
        assert_eq!(e("/d/x.TAR.ZST"), "tar.zst");
        assert_eq!(e("/d/notes.v2.txt"), "txt");
        assert_eq!(e("/d/Makefile"), NO_EXTENSION);
        assert_eq!(e("/d/.bashrc"), NO_EXTENSION);
        assert_eq!(e("/d/.config.toml"), "toml");
        assert_eq!(e("/d/trailing."), NO_EXTENSION);
    }

    fn leaf(path: &str, size: u64, link: Option<(u64, u64)>) -> FileEntry {
        FileEntry {
            path: PathBuf::from(path),
            size,
            owner: None,
            inodes: None,
            entry_type: EntryType::File,
            atime: None,
            at_risk_bytes: None,
            link_id: link,
            mtime: None,
        }
    }

    #[test]
    fn totals_count_links_once_and_group_the_tail() {
        let mut b = Breakdown::default();
        b.add_all(&[
            leaf("a.nc", 100, None),
            leaf("b.nc", 50, Some((1, 9))),
            leaf("b-link.nc", 50, Some((1, 9))),
            leaf("c.log", 30, None),
            leaf("d.txt", 5, None),
        ]);
        let top = b.top(1);
        assert_eq!(
            top,
            [
                TypeTotals {
                    ext: "nc".into(),
                    files: 2,
                    bytes: 150
                },
                TypeTotals {
                    ext: OTHER.into(),
                    files: 2,
                    bytes: 35
                },
            ]
        );
    }
}
