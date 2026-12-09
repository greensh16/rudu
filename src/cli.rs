//! CLI interface definitions for the `rudu` application.
//!
//! This module defines command-line arguments using [`clap`] and exposes:
//!
//! - [`Args`]: the main struct parsed from CLI inputs
//! - [`SortKey`]: an enum for sorting output by `size` or `name`
//!
//! The `Args` struct is used in `main.rs` and other modules to control behavior
//! such as filtering, depth limits, file visibility, and output formatting.
//!
//! # Example
//!
//! ```bash
//! rudu --depth 2 --exclude target node_modules --sort size --output disk.csv
//! ```
//!
//! # Dependencies
//! - [`clap`] for argument parsing and help generation

use crate::thread_pool::ThreadPoolStrategy;
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Command-line arguments for the `rudu` disk usage calculator.
///
/// This struct defines all available command-line options and flags
/// for controlling the behavior of the file system scan and output formatting.
#[derive(Parser, Debug, Clone)]
#[command(
    name = "rudu",
    author = "Sam Green",
    version = env!("CARGO_PKG_VERSION"),
    about,
    // Without this, `--help` and the generated docs show the doc comment
    // above (written for developers) instead of the crate description.
    long_about = None,
    args_conflicts_with_subcommands = true
)]
pub struct Args {
    /// Subcommand; `None` is the usual disk-usage scan.
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Path to scan (defaults to current directory)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Limit output to directories up to N levels deep
    #[arg(long)]
    pub depth: Option<usize>,

    /// Sort output by name or size
    #[arg(long, value_enum, default_value_t = SortKey::Name)]
    pub sort: SortKey,

    /// Show individual files at the target depth (default: true; deprecated,
    /// use --no-files)
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    pub show_files: bool,

    /// Hide individual files; list directories only (replaces --show-files false)
    #[arg(long, conflicts_with = "show_files")]
    pub no_files: bool,

    /// Exclude entries with matching names (e.g., '.git', 'node_modules')
    #[arg(long, value_name = "PATTERN", num_args = 1.., action = clap::ArgAction::Append)]
    pub exclude: Vec<String>,

    /// Also exclude common noise directories (.git, node_modules, target,
    /// __pycache__, tool caches)
    ///
    /// Off by default, because it changes totals so they no longer match `du`.
    /// The full list is printed to stderr when it is applied.
    #[arg(long, default_value_t = false)]
    pub auto_exclude: bool,

    /// Show owner (username) of each file/directory
    #[arg(long, default_value_t = false)]
    pub show_owner: bool,

    /// Write output to FILE instead of stdout (CSV unless --format says otherwise)
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,

    /// Output format: table (terminal), csv, or json
    ///
    /// Defaults to `table` on stdout, or `csv` when --output is given, as
    /// before. `--format csv` or `--format json` without --output writes to
    /// stdout. `table` cannot be written to a file.
    #[arg(long, value_enum, conflicts_with = "report")]
    pub format: Option<OutputFormat>,

    /// Limit the number of CPU threads used (default: use all available)
    #[arg(long, value_name = "N")]
    pub threads: Option<usize>,

    /// Show inode usage (i.e., number of files/subdirectories in each dir)
    #[arg(long, default_value_t = false)]
    pub show_inodes: bool,

    /// Count inodes per directory without reading any file's metadata
    ///
    /// Lists directories only and reports, for each, how many inodes it and
    /// everything beneath it use (as `du --inodes` does). No file is
    /// `stat`ed, which on Lustre spares a round trip to the storage servers
    /// per file, so it is much faster for chasing an inode quota. Sizes,
    /// owners and times are not available; `--sort size` sorts by count.
    /// Hard-linked files count once per link; the cache is not used.
    #[arg(
        long,
        conflicts_with_all = [
            "show_owner", "show_atime", "show_mtime", "older_than",
            "modified_before", "modified_since", "min_size", "max_size",
            "report", "threads_strategy",
        ]
    )]
    pub count_only: bool,

    /// Thread pool strategy for performance optimization (hidden experimental flag)
    #[arg(long = "threads-strategy", value_enum, default_value_t = ThreadPoolStrategy::Default, hide = true)]
    pub threads_strategy: ThreadPoolStrategy,

    /// Disable caching and force a full rescan
    #[arg(long, default_value_t = false)]
    pub no_cache: bool,

    /// Cache TTL in seconds (default: 604800 = 7 days)
    #[arg(long, default_value_t = 604800)]
    pub cache_ttl: u64,

    /// Enable performance profiling and show timing summary
    #[arg(long, default_value_t = false)]
    pub profile: bool,

    /// Set memory usage limit in megabytes (MB), or `auto`
    ///
    /// `auto` uses 90% of the memory limit of the cgroup rudu runs in: the
    /// job's memory request under Slurm or PBS, or a container's limit.
    #[arg(long, value_name = "MB|auto", value_parser = parse_memory_limit)]
    pub memory_limit: Option<MemoryLimit>,

    /// Retries for a transient network-filesystem error (default: 3)
    ///
    /// Applies to reading an entry's metadata and to listing a directory, when
    /// they fail with a timeout, a stale NFS handle, or an interrupted call.
    /// Permission errors and missing files are never retried. 0 disables
    /// retries.
    #[arg(long, value_name = "N", default_value_t = crate::utils::DEFAULT_RETRIES,
          value_parser = clap::value_parser!(u32).range(0..=10))]
    pub retries: u32,

    /// Delay before the first retry in milliseconds; each later one doubles
    #[arg(long, value_name = "MS", default_value_t = crate::utils::DEFAULT_RETRY_DELAY_MS)]
    pub retry_delay: u64,

    /// Show last access time (atime) and access age in days
    ///
    /// For directories this reports the *oldest* entry in the subtree — the one
    /// that will be purged first — plus the bytes beneath it already past the
    /// `--purge-days` threshold.
    #[arg(long, default_value_t = false)]
    pub show_atime: bool,

    /// Access-age threshold in days for "at risk" reporting (NCI /scratch: 100)
    #[arg(long, value_name = "DAYS", default_value_t = crate::atime::DEFAULT_PURGE_DAYS)]
    pub purge_days: u64,

    /// Only show entries not accessed for at least DAYS days (implies --show-atime)
    ///
    /// A number of days, or a number with a unit: 100d, 2w, 3m (30 days), 1y
    /// (365 days).
    #[arg(long, value_name = "DAYS", value_parser = crate::mtime::parse_days)]
    pub older_than: Option<u64>,

    /// Show last modification time; for directories, the newest in the subtree
    #[arg(long, default_value_t = false)]
    pub show_mtime: bool,

    /// Only show entries last modified before TIME (implies --show-mtime)
    ///
    /// TIME is an age (36h, 7d, 2w, 3m = 90 days, 1y = 365 days) or a local
    /// date or time (2025-01-01, 2025-01-01T13:30). A directory counts as
    /// modified when anything beneath it was, so it is shown only if its
    /// whole subtree is older than TIME.
    #[arg(long, value_name = "TIME", value_parser = crate::mtime::parse_time_spec)]
    pub modified_before: Option<crate::mtime::TimeSpec>,

    /// Only show entries modified at or after TIME (implies --show-mtime)
    ///
    /// Same TIME forms as --modified-before. A directory is shown when
    /// anything beneath it was modified since TIME. Give both flags for a
    /// window.
    #[arg(long, value_name = "TIME", value_parser = crate::mtime::parse_time_spec)]
    pub modified_since: Option<crate::mtime::TimeSpec>,

    /// Summarise space by file type (extension) after the listing
    ///
    /// The largest types and their share of the scanned bytes, on stderr (and
    /// in `summary.types` with --format json). Judged by file name only: no
    /// file is opened.
    #[arg(long, conflicts_with = "count_only")]
    pub types: bool,

    /// Hide entries smaller than SIZE (e.g. 10MB, 1.5GiB, 4096)
    ///
    /// A display filter only: hidden entries still count toward their parent
    /// directories' totals, so the sizes shown stay correct. Units are decimal
    /// by default (KB/MB/GB = powers of 1000), matching the sizes rudu prints;
    /// use KiB/MiB/GiB for powers of 1024.
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub min_size: Option<u64>,

    /// Hide entries larger than SIZE (e.g. 100MB, 2GiB)
    ///
    /// The upper-bound counterpart to `--min-size`, with the same units. A
    /// display filter only: hidden entries still count toward their parents'
    /// totals. Combine the two for a size band: `--min-size 1MB --max-size 10MB`.
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub max_size: Option<u64>,

    /// Write an HTML stocktake report to FILE instead of printing a table
    ///
    /// Scans every `--source` (or PATH, if no sources are given) and reports
    /// storage, inodes, and access age per owner and per source. Implies
    /// owner resolution; `--depth`, `--sort`, `--older-than`, and `--min-size`
    /// do not apply. `--purge-days` sets the "not accessed" threshold.
    #[arg(long, value_name = "FILE", conflicts_with = "output")]
    pub report: Option<PathBuf>,

    /// Compare this scan with an earlier JSON scan instead of listing it
    ///
    /// Prints what grew, shrank, appeared or vanished since OLD.json, in the
    /// --format chosen (table by default), like `rudu diff`. Only the rows
    /// this scan displays are compared, so match the earlier scan's --depth.
    #[arg(long, value_name = "OLD.json", conflicts_with = "report")]
    pub compare: Option<PathBuf>,

    /// Data sources for --report: directories to scan, as PATH or LABEL=PATH
    ///
    /// Without a label, the directory's own name is used, so
    /// `--source /g/data/gb02 /g/data/if69` reports `gb02` and `if69`.
    #[arg(
        long,
        value_name = "[LABEL=]PATH",
        num_args = 1..,
        action = clap::ArgAction::Append,
        value_parser = crate::report::parse_source,
        requires = "report"
    )]
    pub source: Vec<crate::report::Source>,

    /// Title shown at the top of the --report page
    #[arg(
        long,
        value_name = "TEXT",
        default_value = "Data Stocktake",
        requires = "report"
    )]
    pub report_title: String,

    /// Apply the named preset from the config file (built in: hpc, dev)
    #[arg(long, value_name = "NAME")]
    pub preset: Option<String>,

    /// Read defaults from FILE instead of ~/.rudu.toml (or $RUDU_CONFIG)
    #[arg(long, value_name = "FILE", conflicts_with = "no_config")]
    pub config: Option<PathBuf>,

    /// Ignore the config file; use built-in defaults only
    #[arg(long, default_value_t = false)]
    pub no_config: bool,

    /// Write a commented starter config file and exit
    ///
    /// Writes to --config FILE if given, else $RUDU_CONFIG, else ~/.rudu.toml.
    /// An existing file is never overwritten.
    #[arg(long, default_value_t = false)]
    pub init_config: bool,

    /// Memory check interval in milliseconds for memory monitoring (hidden experimental flag)
    #[arg(
        long = "memory-check-interval-ms",
        value_name = "MS",
        default_value_t = 200,
        hide = true
    )]
    pub memory_check_interval_ms: u64,
}

impl Default for Args {
    /// The same values `rudu` runs with when given no arguments.
    ///
    /// Derived by parsing an empty argument list rather than repeating the
    /// literals, so this can never drift from the `#[arg(default_value_t)]`
    /// attributes above. Every field has a default, so the parse cannot fail.
    ///
    /// Benchmarks and tests build `Args` with `..Default::default()` so that
    /// adding a new flag does not break every call site.
    fn default() -> Self {
        Args::try_parse_from(["rudu"]).expect("Args has a default for every field")
    }
}

impl Args {
    /// The output format this run will use, after applying defaults.
    ///
    /// # Errors
    /// `--format table` together with `--output`: the table is for terminals,
    /// and silently writing CSV instead would surprise.
    pub fn output_format(&self) -> anyhow::Result<OutputFormat> {
        match (self.format, &self.output) {
            (Some(OutputFormat::Table), Some(_)) => anyhow::bail!(
                "--format table writes to the terminal; use --format csv or \
                 --format json with --output"
            ),
            (Some(format), _) => Ok(format),
            (None, Some(_)) => Ok(OutputFormat::Csv),
            (None, None) => Ok(OutputFormat::Table),
        }
    }
}

/// The value of `--memory-limit`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MemoryLimit {
    /// A limit in MB (MiB: the monitor counts 1024 × 1024 bytes).
    Mb(u64),
    /// 90% of the cgroup memory limit, resolved at startup.
    Auto,
}

fn parse_memory_limit(s: &str) -> Result<MemoryLimit, String> {
    if s.eq_ignore_ascii_case("auto") {
        return Ok(MemoryLimit::Auto);
    }
    match s.parse::<u64>() {
        Ok(0) => Err("must be greater than 0".into()),
        Ok(n) => Ok(MemoryLimit::Mb(n)),
        Err(_) => Err("expected a number of MB, or `auto`".into()),
    }
}

/// Subcommands. Scanning flags do not apply to them.
#[derive(Subcommand, Debug, Clone)]
pub enum Command {
    /// Delete directory trees, or the files in them matching filters, in parallel
    ///
    /// A dry run unless --yes is given: it reports what would be removed and
    /// deletes nothing. Without filters each PATH is removed entirely, like
    /// `rm -rf`. With --older-than, --min-size or --max-size only matching
    /// files are removed and directories are kept (see --remove-empty-dirs).
    ///
    /// Symlinks are removed, never followed, and the walk never crosses into
    /// another filesystem. Access ages always come from a fresh lstat, never
    /// the scan cache.
    Rm(RmArgs),

    /// Compare two JSON scans: what grew, shrank, appeared or vanished
    ///
    /// OLD and NEW are `rudu --format json` documents of the same tree, taken
    /// at different times (from cron or a batch job, say). Paths are matched
    /// relative to each scan's root, and only rows written to both can be
    /// compared, so use the same --depth for both scans. Largest change
    /// first. Scans taken with --count-only compare inode counts.
    Diff(DiffArgs),

    /// Find duplicate files: identical contents under different names
    ///
    /// Reads file contents, unlike every other rudu command, but as little as
    /// it can: only files sharing a size with another are opened, then
    /// compared on their first and last 4 KiB, and only files still matching
    /// are hashed in full. --estimate reports the most that would be read,
    /// without reading anything. Hard links are one file, not duplicates.
    /// Reports only; it never deletes.
    Dupes(DupesArgs),
}

/// Arguments of `rudu dupes`.
#[derive(clap::Args, Debug, Clone)]
pub struct DupesArgs {
    /// Directories to search (together: a copy in one and its twin in
    /// another are found)
    #[arg(required = true, value_name = "PATH")]
    pub paths: Vec<PathBuf>,

    /// Ignore files smaller than SIZE (default: 1 byte; e.g. 1MB)
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub min_size: Option<u64>,

    /// Skip entries with matching names, and anything beneath them
    #[arg(long, value_name = "PATTERN", num_args = 1.., action = clap::ArgAction::Append)]
    pub exclude: Vec<String>,

    /// Report how much would be read, and read nothing
    #[arg(long)]
    pub estimate: bool,

    /// Show at most N duplicate sets, most reclaimable first (0 = all)
    #[arg(long, value_name = "N", default_value_t = 50)]
    pub limit: usize,

    /// Output format: table (terminal), csv, or json
    #[arg(long, value_enum)]
    pub format: Option<OutputFormat>,

    /// Write to FILE instead of stdout
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,

    /// Threads reading files (default: up to 8; 4 on network filesystems)
    #[arg(long, value_name = "N")]
    pub threads: Option<usize>,
}

/// Arguments of `rudu diff`.
#[derive(clap::Args, Debug, Clone)]
pub struct DiffArgs {
    /// The earlier scan (JSON)
    #[arg(value_name = "OLD.json")]
    pub old: PathBuf,

    /// The later scan (JSON)
    #[arg(value_name = "NEW.json")]
    pub new: PathBuf,

    /// Show at most N changes, largest first (0 = all)
    #[arg(long, value_name = "N", default_value_t = 50)]
    pub limit: usize,

    /// Hide changes smaller than SIZE (e.g. 1GB; an inode count for
    /// --count-only scans)
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub min_change: Option<u64>,

    /// Only show paths up to N levels below the root
    #[arg(long, value_name = "N")]
    pub depth: Option<usize>,

    /// Output format: table (terminal), csv, or json
    ///
    /// Defaults to table, or with --output to json for a `.json` file and
    /// csv otherwise.
    #[arg(long, value_enum)]
    pub format: Option<OutputFormat>,

    /// Write to FILE instead of stdout
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

/// Arguments of `rudu rm`.
#[derive(clap::Args, Debug, Clone)]
pub struct RmArgs {
    /// Files or directories to remove (or to remove matching files from)
    #[arg(required = true, value_name = "PATH")]
    pub paths: Vec<PathBuf>,

    /// Actually delete. Without it, nothing is removed
    #[arg(long)]
    pub yes: bool,

    /// Only remove files not accessed for at least DAYS days (or 2w, 3m, 1y)
    #[arg(long, value_name = "DAYS", value_parser = crate::mtime::parse_days)]
    pub older_than: Option<u64>,

    /// Only remove files last modified before TIME (7d, 3m, 2025-01-01, …)
    #[arg(long, value_name = "TIME", value_parser = crate::mtime::parse_time_spec)]
    pub modified_before: Option<crate::mtime::TimeSpec>,

    /// Only remove files modified at or after TIME
    #[arg(long, value_name = "TIME", value_parser = crate::mtime::parse_time_spec)]
    pub modified_since: Option<crate::mtime::TimeSpec>,

    /// Only remove files using at least SIZE on disk (e.g. 10MB, 1.5GiB)
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub min_size: Option<u64>,

    /// Only remove files using at most SIZE on disk
    #[arg(long, value_name = "SIZE", value_parser = crate::utils::parse_size)]
    pub max_size: Option<u64>,

    /// Never remove entries with matching names, or anything beneath them
    #[arg(long, value_name = "PATTERN", num_args = 1.., action = clap::ArgAction::Append)]
    pub exclude: Vec<String>,

    /// With filters: also remove directories left empty (never PATH itself)
    #[arg(long)]
    pub remove_empty_dirs: bool,

    /// Print every path removed (or that would be) to stdout
    #[arg(long)]
    pub list: bool,

    /// Number of threads (default: all cores; 8 on network filesystems, however few cores)
    #[arg(long, value_name = "N")]
    pub threads: Option<usize>,
}

/// Output format selected by `--format` (see [`Args::output_format`]).
#[derive(Copy, Clone, PartialEq, Eq, ValueEnum, Debug)]
pub enum OutputFormat {
    /// Human-readable table on stdout
    Table,
    /// CSV, one row per entry
    Csv,
    /// One JSON document (schema in the user guide's JSON schema page)
    Json,
}

/// Enum for specifying how to sort scan results.
///
/// # Variants
/// * `Name` - Sort entries alphabetically by path name
/// * `Size` - Sort entries by size in descending order (largest first)
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Debug)]
pub enum SortKey {
    Name,
    Size,
}

/// A single record of output (used for CSV serialization).
///
/// # Fields
/// * `entry_type` - "DIR" or "FILE"
/// * `size_bytes` - Size in bytes (empty with `--count-only`)
/// * `size_human` - Human-readable size (e.g., "1.2 MB")
/// * `owner` - Optional owner username
/// * `path` - Full path to the file or directory
/// * `inodes` - Optional inode count for directories
/// * `atime` - Last access date (`YYYY-MM-DD`), only with `--show-atime`
/// * `atime_unix` - Last access time as Unix seconds, only with `--show-atime`
/// * `age_days` - Whole days since last access, only with `--show-atime`
/// * `at_risk_bytes` - Directories only: bytes past the `--purge-days`
///   threshold beneath this directory
/// * `mtime` - Last modification (`YYYY-MM-DD HH:MM`), only with `--show-mtime`;
///   for directories the newest in the subtree
/// * `mtime_unix` - Last modification as Unix seconds, only with `--show-mtime`
#[derive(Debug, serde::Serialize)]
pub struct CsvEntry {
    pub entry_type: String,
    pub size_bytes: Option<u64>,
    pub size_human: Option<String>,
    pub owner: Option<String>,
    pub path: String,
    pub inodes: Option<u64>,
    pub atime: Option<String>,
    pub atime_unix: Option<u64>,
    pub age_days: Option<u64>,
    pub at_risk_bytes: Option<u64>,
    pub mtime: Option<String>,
    pub mtime_unix: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_memory_limit_parsing() {
        // Test with memory limit specified
        let args = Args::try_parse_from(["rudu", "--memory-limit", "512"]).unwrap();
        assert_eq!(args.memory_limit, Some(MemoryLimit::Mb(512)));
        let args = Args::try_parse_from(["rudu", "--memory-limit", "auto"]).unwrap();
        assert_eq!(args.memory_limit, Some(MemoryLimit::Auto));
        assert!(Args::try_parse_from(["rudu", "--memory-limit", "0"]).is_err());

        // Test without memory limit (should be None)
        let args = Args::try_parse_from(["rudu"]).unwrap();
        assert_eq!(args.memory_limit, None);

        // Test with invalid memory limit (should fail)
        let result = Args::try_parse_from(["rudu", "--memory-limit", "invalid"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_default_values() {
        let args = Args::try_parse_from(["rudu"]).unwrap();

        assert_eq!(args.path, PathBuf::from("."));
        assert_eq!(args.depth, None);
        assert_eq!(args.sort, SortKey::Name);
        assert!(args.show_files);
        assert_eq!(args.exclude, Vec::<String>::new());
        assert!(!args.show_owner);
        assert_eq!(args.output, None);
        assert_eq!(args.threads, None);
        assert!(!args.show_inodes);
        assert!(!args.no_cache);
        assert_eq!(args.cache_ttl, 604800);
        assert!(!args.profile);
        assert_eq!(args.memory_limit, None);
        assert_eq!(args.memory_check_interval_ms, 200);
        assert!(!args.show_atime);
        assert_eq!(args.purge_days, 100);
        assert_eq!(args.older_than, None);
        assert_eq!(args.min_size, None);
        assert_eq!(args.max_size, None);
        assert_eq!(args.format, None);
        assert!(!args.auto_exclude);
        assert_eq!(args.report, None);
        assert!(args.source.is_empty());
        assert!(args.command.is_none());
        assert!(!args.show_mtime);
        assert_eq!(args.modified_before, None);
        assert_eq!(args.modified_since, None);
        assert_eq!(args.preset, None);
        assert_eq!(args.config, None);
        assert!(!args.no_config);
        assert!(!args.init_config);
    }

    #[test]
    fn test_mtime_flags_and_older_than_units() {
        let args = Args::try_parse_from([
            "rudu",
            "--modified-before",
            "1y",
            "--modified-since",
            "2020-01-01",
            "--older-than",
            "3m",
        ])
        .unwrap();
        assert_eq!(args.modified_before.unwrap().as_str(), "1y");
        assert_eq!(args.modified_since.unwrap().as_str(), "2020-01-01");
        assert_eq!(args.older_than, Some(90));

        // A bare day count still works, as it always has.
        let args = Args::try_parse_from(["rudu", "--older-than", "100"]).unwrap();
        assert_eq!(args.older_than, Some(100));
        // But a bare number is ambiguous for a time.
        assert!(Args::try_parse_from(["rudu", "--modified-before", "7"]).is_err());

        let args = Args::try_parse_from([
            "rudu",
            "rm",
            "x",
            "--modified-before",
            "2w",
            "--older-than",
            "1y",
        ])
        .unwrap();
        let Some(Command::Rm(rm)) = args.command else {
            panic!("expected rm");
        };
        assert_eq!(rm.modified_before.unwrap().as_str(), "2w");
        assert_eq!(rm.older_than, Some(365));
    }

    #[test]
    fn test_rm_subcommand_parsing() {
        let args =
            Args::try_parse_from(["rudu", "rm", "a", "b", "--yes", "--older-than", "100"]).unwrap();
        let Some(Command::Rm(rm)) = args.command else {
            panic!("expected rm");
        };
        assert_eq!(rm.paths, [PathBuf::from("a"), PathBuf::from("b")]);
        assert!(rm.yes);
        assert_eq!(rm.older_than, Some(100));

        // Dry run by default.
        let args = Args::try_parse_from(["rudu", "rm", "a"]).unwrap();
        let Some(Command::Rm(rm)) = args.command else {
            panic!("expected rm");
        };
        assert!(!rm.yes);

        // Paths are required: `rm` never defaults to the current directory.
        assert!(Args::try_parse_from(["rudu", "rm"]).is_err());
        assert!(Args::try_parse_from(["rudu", "rm", "--yes"]).is_err());
        // Scan flags and the subcommand do not mix.
        assert!(Args::try_parse_from(["rudu", "--depth", "1", "rm", "a"]).is_err());
        assert!(Args::try_parse_from(["rudu", "rm", "a", "--depth", "1"]).is_err());
    }

    #[test]
    fn test_default_impl_matches_cli_defaults() {
        // Guards the `..Default::default()` used across benches and tests: if
        // Default ever drifted from the parsed defaults, those call sites would
        // silently benchmark something other than what `rudu` actually runs.
        let parsed = Args::try_parse_from(["rudu"]).unwrap();
        let defaulted = Args::default();

        assert_eq!(parsed.path, defaulted.path);
        assert_eq!(parsed.sort, defaulted.sort);
        assert_eq!(parsed.show_files, defaulted.show_files);
        assert_eq!(parsed.cache_ttl, defaulted.cache_ttl);
        assert_eq!(parsed.purge_days, defaulted.purge_days);
        assert_eq!(
            parsed.memory_check_interval_ms,
            defaulted.memory_check_interval_ms
        );
    }

    #[test]
    fn test_min_size_flag_parsing() {
        let args = Args::try_parse_from(["rudu", "--min-size", "10MB"]).unwrap();
        assert_eq!(args.min_size, Some(10_000_000));

        // Binary units are available for anyone who wants powers of 1024.
        let args = Args::try_parse_from(["rudu", "--min-size", "1GiB"]).unwrap();
        assert_eq!(args.min_size, Some(1_073_741_824));

        // A bare number is a byte count.
        let args = Args::try_parse_from(["rudu", "--min-size", "4096"]).unwrap();
        assert_eq!(args.min_size, Some(4096));

        // The parser rejects nonsense at the CLI boundary rather than silently
        // filtering on 0 and showing everything.
        assert!(Args::try_parse_from(["rudu", "--min-size", "big"]).is_err());
        assert!(Args::try_parse_from(["rudu", "--min-size", "10 flurbs"]).is_err());
    }

    #[test]
    fn test_atime_flag_parsing() {
        let args = Args::try_parse_from(["rudu", "--show-atime", "--older-than", "100"]).unwrap();
        assert!(args.show_atime);
        assert_eq!(args.older_than, Some(100));

        // A site with a different policy window
        let args = Args::try_parse_from(["rudu", "--purge-days", "30"]).unwrap();
        assert_eq!(args.purge_days, 30);

        assert!(Args::try_parse_from(["rudu", "--older-than", "soon"]).is_err());
    }

    #[test]
    fn test_output_format_defaults_and_conflicts() {
        let fmt = |argv: &[&str]| {
            let mut full = vec!["rudu"];
            full.extend_from_slice(argv);
            Args::try_parse_from(full).unwrap().output_format()
        };
        assert_eq!(fmt(&[]).unwrap(), OutputFormat::Table);
        // --output alone keeps meaning CSV, as it always has.
        assert_eq!(fmt(&["--output", "o.csv"]).unwrap(), OutputFormat::Csv);
        assert_eq!(fmt(&["--format", "json"]).unwrap(), OutputFormat::Json);
        assert_eq!(
            fmt(&["--format", "json", "--output", "o.json"]).unwrap(),
            OutputFormat::Json
        );
        assert_eq!(fmt(&["--format", "csv"]).unwrap(), OutputFormat::Csv);
        assert!(fmt(&["--format", "table", "--output", "o.txt"]).is_err());
        assert!(Args::try_parse_from(["rudu", "--format", "xml"]).is_err());
        assert!(Args::try_parse_from(["rudu", "--format", "json", "--report", "r.html"]).is_err());
    }

    #[test]
    fn test_report_flag_parsing() {
        let args = Args::try_parse_from([
            "rudu",
            "--report",
            "stocktake.html",
            "--source",
            "/g/data/gb02",
            "proj=/g/data/if69",
        ])
        .unwrap();
        assert_eq!(args.report, Some(PathBuf::from("stocktake.html")));
        let labels: Vec<_> = args.source.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["gb02", "proj"]);
        assert_eq!(args.source[1].path, PathBuf::from("/g/data/if69"));

        // Sources only mean something for a report, and a report replaces the
        // CSV output rather than adding to it.
        assert!(Args::try_parse_from(["rudu", "--source", "/tmp"]).is_err());
        assert!(Args::try_parse_from(["rudu", "--report", "r.html", "--output", "o.csv"]).is_err());
    }

    #[test]
    fn test_memory_limit_with_other_args() {
        let args = Args::try_parse_from([
            "rudu",
            "--memory-limit",
            "1024",
            "--depth",
            "3",
            "--threads",
            "4",
            "/some/path",
        ])
        .unwrap();

        assert_eq!(args.memory_limit, Some(MemoryLimit::Mb(1024)));
        assert_eq!(args.depth, Some(3));
        assert_eq!(args.threads, Some(4));
        assert_eq!(args.path, PathBuf::from("/some/path"));
    }

    #[test]
    fn test_memory_check_interval_parsing() {
        // Test with custom memory check interval
        let args = Args::try_parse_from(["rudu", "--memory-check-interval-ms", "500"]).unwrap();
        assert_eq!(args.memory_check_interval_ms, 500);

        // Test default value
        let args = Args::try_parse_from(["rudu"]).unwrap();
        assert_eq!(args.memory_check_interval_ms, 200);

        // Test with invalid value (should fail)
        let result = Args::try_parse_from(["rudu", "--memory-check-interval-ms", "invalid"]);
        assert!(result.is_err());
    }
}
