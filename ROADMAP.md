# rudu Roadmap — v1.8.0 → v2.0.0

Current release: **v1.8.0**

Each minor version below represents a focused release theme. Patch releases (e.g. v1.8.x) will carry bug fixes and small improvements between minors. Breaking changes are reserved for v2.0.0.

Shipped work is summarised below; see `CHANGELOG.md` for details. Work that slipped from its planned release has been carried forward rather than deleted, so each theme below is shifted later than in the original plan — two minor versions, after v1.7.0 shipped parallel deletion in place of its planned theme.

---

## Shipped

### v1.5.0 — Access Age & Size Filtering

*Planned as "Output Formats & Filtering"; shipped with a different headline feature. The unshipped output and filtering items moved to v1.6.0.*

- **Access-age reporting** for scratch purge policies — `--show-atime`, `--purge-days` (default 100, NCI `/scratch`), and `--older-than DAYS`. Directories report their oldest leaf and the bytes past the threshold; a summary by age band goes to stderr. *(Not in the original plan.)*
- **`--min-size`** — human-friendly units (`10KB`, `100MB`, `5GiB`), decimal by default to match printed sizes; a display filter, so totals are unaffected. Composes with `--exclude`, `--depth`, and `--show-files`.
- **Published to crates.io as `rudu-hpc`**; the command and library are still `rudu`. *(Not in the original plan.)*
- `Args: Default`, so new flags no longer break every test and bench call site.

### v1.5.1 — HPC Portability

- **Static musl Linux binaries**, so releases run on older enterprise Linux (e.g. Gadi, glibc 2.28). The release job asserts no glibc dependency. *(Not in the original plan.)*

### v1.6.0 — Reports, Output Formats & Filtering

*Theme: make rudu's output programmable and shareable, and its input filters precise.*

Every planned item shipped; see `CHANGELOG.md`.

**Reports**
- **`--report FILE --source [LABEL=]PATH...`** — scans several data sources and writes a self-contained HTML stocktake — storage, inodes, and access age per owner and per source
- **Report totals deduplicate hard links by `(dev, ino)`** — across all sources and on cache-hit runs; report totals now match `du`

**Output** *(carried from the v1.5.0 plan)*
- **`--format json`** — `scan_info`, `entries`, and `summary` blocks; schema in `docs/src/reference/json-schema.md`
- **`--format csv`** — CSV to stdout or `--output`; one shared row conversion, so CSV and JSON cannot drift

**Filtering** *(carried from the v1.5.0 plan)*
- **`--max-size`** — same units as `--min-size`; together they select a size band

**Defaults & UX** *(carried from the v1.5.0 plan)*
- **Auto-exclusions for common noise directories** — as opt-in `--auto-exclude` rather than the planned default-on with `--no-auto-exclude`: excluded data is not counted, so a default would silently break `du`-matching totals, and on shared storage a `target` directory can be real data
- **Smart thread count** — by filesystem type rather than the planned size-based pre-scan: on network/parallel filesystems (Lustre, NFS, GPFS, …) the default is capped at 8 threads to spare shared metadata servers; local filesystems keep all cores; `--threads` always wins

**Quality** *(carried from the v1.5.0 plan)*
- **Property-based tests (`proptest`)** — `parse_size` and the display filters
- **Performance regression tests in CI** — `perf` job on PRs compares release builds of the PR and its base (`scripts/perf_check.py`); JSON output measured within ±1% of CSV (target < 5%)

### v1.7.0 — Parallel Deletion

*Planned as "Modification-Time Filtering & Configuration"; shipped with a different headline feature. The planned theme moved, unchanged, to v1.8.0.*

- **`rudu rm PATH...`** — parallel deletion: whole trees, or with `--older-than`/`--min-size`/`--max-size` only the matching files (`--remove-empty-dirs` to prune what is left empty). *(Not in the original plan.)*
- **Dry run unless `--yes`**; refuses `/`, `.`, `..`, and overlapping paths; never follows symlinks (fd-relative `openat`/`unlinkat`, so a mid-run symlink swap cannot redirect it); never crosses filesystems; never uses the cache to select files
- **On network filesystems, 8 threads regardless of core count** — deletes wait on the metadata server, not the CPU. Gadi `/scratch`, 100k files, one core: 4.6s vs 20.2s for `rm -rf` (4.4×)
- CI lints both musl release targets and macOS-only code; the release job smoke-tests each runnable binary

### v1.8.0 — Modification-Time Filtering & Configuration

*Theme: give users control over when things were last changed, and a place to save their preferences.* Every planned item shipped; see `CHANGELOG.md`.

**Modification-time filtering**
- **`--modified-before` / `--modified-since`** — ages (`36h`, `7d`, `2w`, `3m`, `1y`; months and years are fixed 30/365 days) or local dates and times (`2025-01-01`, `2025-01-01T13:30`, RFC 3339). A directory's mtime is the newest in its subtree, so `--modified-before 1y` finds whole idle trees. Also on `rudu rm`
- **`--older-than` accepts `100d`, `2w`, `3m`, `1y`**; bare day counts keep working
- **`--show-mtime`**, and `mtime`/`mtime_unix` in CSV and JSON (appended columns; JSON `schema_version` stays 1)

**Configuration file**
- **`~/.rudu.toml`** — `[defaults]` and `[presets.NAME]`, keyed by long flag name; `--config FILE`, `$RUDU_CONFIG`, `--no-config`
- **`rudu --init-config`** writes a commented starter file
- **`--preset hpc` / `--preset dev`** built in, overridable in the file
- CLI flags always override the config file

**Reliability**
- **Structured error reporting** — unreadable entries are counted by kind, warned about on stderr, and reported in JSON `summary.errors`; before, they were silently dropped
- **Graceful Ctrl+C, and `SIGTERM`** — partial results are written and flagged; exit status 130/143. `SIGTERM` covers batch jobs hitting walltime
- **Network filesystem retry** — scoped down from the plan: transient `lstat` failures (`ETIMEDOUT`, `ESTALE`, `EINTR`, `EAGAIN`) are retried up to 3 times with 50/100/200 ms backoff. Directory listings are not retried, and nothing is configurable; configurable timeouts and retry counts remain in v1.11.0

---

## v1.9.0 — Interactive TUI

*Theme: explore large directory trees without running rudu repeatedly.*

- `--interactive` launches a full-screen terminal UI (built on `ratatui`)
- Tree navigation with arrow keys; Enter to descend, Backspace to go up
- Live re-sort by size or name, live filter by `--min-size` and `--exclude` pattern
- Press `/` to search by path fragment
- Press `x` to mark a directory excluded from the current view
- Press `e` to export the current view to CSV or JSON
- Memory and scan-progress indicator in the status bar
- `--interactive` is a feature flag in `Cargo.toml`; binary size unaffected when not compiled in

---

## v1.10.0 — Analysis & Advanced Memory

*Theme: answer "what is taking up space and can I recover any of it?" without leaving rudu.*

**Compression & duplicate analysis**
- `--analyze-compression` — estimates compressibility per file using magic-number type detection; reports potential savings in terminal and JSON output
- Duplicate detection: files with identical size + partial hash are flagged in a `duplicates` block in JSON output
- File type distribution summary (text, source, binary, media, archives)

**Advanced memory management**
- Container-aware limits: reads `cgroup` memory limits on Linux so `--memory-limit` defaults sensibly inside Docker/Kubernetes
- NUMA-aware thread pool: pins worker threads to local NUMA nodes when available
- Dynamic thread scaling: sheds threads when memory pressure rises above 80% of limit. (Today, `--memory-limit` disables caching at 95% and stops at 100%, but the thread count is fixed at startup.)

---

## v1.11.0 — Network Filesystems & Watch Mode

*Theme: extend rudu to filesystems that are slow, remote, or changing.*

**Network filesystem support**
- Configurable I/O timeout and retry count for NFS/SMB mounts
- Metadata-only mode (`--stat-only`) that skips block reads on remote filesystems, trading accuracy for speed
- Per-mount-point thread limits to avoid saturating remote servers

**Watch mode**
- `--watch` polls the scanned directory at a configurable interval and re-renders the output when sizes change
- Works in both terminal table and TUI modes
- Integrates with the existing cache so only modified subtrees are rescanned on each tick

**Plugin system (preview)**
- Stable `rudu_plugin` crate with a trait for custom output formatters and analysis passes
- Plugins loaded as shared libraries via `--plugin path/to/plugin.so`
- API is marked `#[unstable]` — breaking changes allowed until v2.0.0 stabilises it

---

## v2.0.0 — Library Mode & Stable API

*Theme: rudu graduates from a CLI tool to a reusable component.*

**Breaking changes**
- CLI flag renames and removals accumulated since v1.5.0 land here (a migration guide will be published alongside the release)
- Minimum supported Rust edition bumped

**Library crate**
- Starting point: `src/lib.rs` already exposes every module as `use rudu::…`, but with no stability guarantees
- `rudu` is split into `rudu-cli` (the binary) and `rudu-lib` (the library crate, published separately)
- `rudu-lib` exposes a stable public API: `Scanner`, `ScanResult`, `FilterSet`, `OutputRenderer`
- Full documentation and examples for embedding rudu in other tools

**Plugin API stabilisation**
- The `rudu_plugin` trait from v1.11.0 is stabilised and semver-guaranteed from v2.0.0 onward

**Platform parity**
- Windows promoted to first-class: RSS monitoring, block-size calculation, and owner lookup all implemented natively (no WSL requirement)
- WASM target: `rudu-lib` compiles to `wasm32-unknown-unknown` for use in browser-based filesystem tools

**Cloud storage (experimental)**
- `--source s3://bucket/prefix` and `--source gs://bucket/prefix` list object sizes from S3 and GCS without downloading data; requires optional `rudu-cloud` feature flag
- Builds on the `--source` flag from v1.6.0 reports, which today accepts only local directories: `parse_source` must recognise a URL scheme before trying the `LABEL=PATH` form, so a cloud source can sit in the same stocktake as `/g/data` projects

---

## Dependency Additions by Version

| Version | New dependencies |
|---------|-----------------|
| v1.5.0 | none (`chrono` was already a dependency) |
| v1.6.0 | `proptest` (dev) — added |
| v1.7.0 | none |
| v1.8.0 | `toml` — added |
| v1.9.0 | `ratatui`, `crossterm` (feature-gated) |
| v1.10.0 | `sha2`, `flate2` |
| v1.11.0 | `notify` (watch mode) |
| v2.0.0 | `rudu-lib` split; optional `aws-sdk-s3`, `google-cloud-storage` |

---

## Compatibility Policy

- **Patch releases** (v1.x.y): backwards-compatible bug fixes only.
- **Minor releases** (v1.x.0): new features; all v1.4.x CLI options remain valid through v1.x, and options added since keep their meaning. That covers `--profile` (performance timing, since v1.3.0) and `--older-than` (access age, since v1.5.0), which is why planned features use new flag names.
- **v2.0.0**: breaking changes are permitted. A migration guide and a deprecation period of at least one minor release will precede any removal.
- **Cache files**: on-disk cache format is stable within a major version. v2.0.0 will ship a cache migration path.
