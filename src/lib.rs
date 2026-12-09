//! Library crate for rudu
//!
//! This exposes the modules needed for testing and potential library usage.
//!
//! # Features
//!
//! - **File System Scanning**: Efficiently scan directories with parallel processing
//! - **Modular Output System**: Pluggable output formatters for different use cases
//! - **Data Structures**: Core types like `FileEntry` for representing filesystem entries
//! - **Utilities**: Helper functions for disk usage calculation and file processing
//!
//! # Modules
//!
//! - [`atime`]: Access-age reporting against a scratch purge policy
//! - [`cache`]: Disk-based caching system for improved performance
//! - [`data`]: Core data structures (`FileEntry`, `EntryType`)
//! - [`diff`]: Comparing two scans (`rudu diff`, `--compare`)
//! - [`cgroup`]: The cgroup memory limit, for `--memory-limit auto`
//! - [`cli`]: Command-line interface definitions
//! - [`dupes`]: Duplicate files (`rudu dupes`)
//! - [`filter`]: Display filters applied after the scan (`--depth`, `--min-size`, …)
//! - [`config`]: The `~/.rudu.toml` configuration file and presets
//! - [`interrupt`]: Ctrl+C / `SIGTERM` handling, so partial results are kept
//! - [`mtime`]: Modification-time filters and the `7d`/`2w` age syntax
//! - [`output`]: Modular output formatters (terminal, CSV)
//! - [`progress`]: Live scan progress counters
//! - [`remove`]: Parallel deletion (`rudu rm`)
//! - [`report`]: Multi-source HTML stocktake report (`--report`)
//! - [`scan`]: File system scanning functionality
//! - [`thread_pool`]: Thread pool configuration strategies for performance optimization
//! - [`types`]: Space by file type (extension)
//! - [`utils`]: Utility functions for disk usage and file operations

pub mod atime;
pub mod cache;
pub mod cgroup;
pub mod cli;
pub mod config;
pub mod data;
pub mod diff;
pub mod dupes;
pub mod filter;
pub mod interrupt;
pub mod memory;
pub mod metrics;
pub mod mtime;
pub mod output;
pub mod progress;
pub mod remove;
pub mod report;
pub mod scan;
pub mod thread_pool;
pub mod types;
pub mod utils;

pub use cli::Args;
pub use data::{EntryType, FileEntry};
