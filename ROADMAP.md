# rudu Roadmap — v1.8.0 → v2.1.0

Current release: **v1.8.0**

rudu is a `du` for shared HPC storage: metadata-only scans that are gentle on
Lustre and NFS, numbers that match `du`, and static binaries that run on old
enterprise Linux. The plan below keeps to that. It was revised after v1.8.0:
v1.10.0 and v1.11.0 were folded into v1.9.0, the Interactive TUI moved to
v2.1.0 to build on the v2.0.0 library, and items that conflicted with those
constraints were reshaped or dropped. Each change is explained under
[What changed in this revision](#what-changed-in-this-revision).

Each minor version has one theme. Patch releases (e.g. v1.9.x) carry bug fixes
between minors. Breaking changes wait for v2.0.0 and are announced with
deprecation warnings in v1.9.0 first.

**Ground rules for every release**, from lessons already paid for:

- **Metadata only by default.** A normal scan never reads file contents. Anything
  that does is a separate, explicit command.
- **Totals match `du`.** Display options hide rows; only `--exclude` changes
  totals.
- **Static musl release binaries stay.** No feature may need `dlopen`, a
  system library, or a newer glibc.
- **Gentle on shared filesystems.** No new per-file syscalls on the default
  path, and thread caps on network filesystems stay.
- **Measured.** The `perf` CI gate (scan +20%, JSON vs CSV +10%) applies to
  every change.

---

## Shipped

Summaries of what each release delivered; `CHANGELOG.md` has the details.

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
- **Network filesystem retry** — scoped down from the plan: transient `lstat` failures (`ETIMEDOUT`, `ESTALE`, `EINTR`, `EAGAIN`) are retried up to 3 times with 50/100/200 ms backoff. Directory listings are not retried, and nothing is configurable; configurable retries are planned for v1.9.0

---

## v1.9.0 — HPC Operations

*Theme: the jobs HPC users actually run against quotas, purges and batch
limits. Combines the useful parts of the former v1.10.0 and v1.11.0; the
Interactive TUI, previously planned here, moved to
[v2.1.0](#v210--interactive-tui).*

**Status: implemented, not yet released** (see `CHANGELOG.md`,
"Unreleased"). Two items changed during implementation; both are marked
below.

### Fixes and groundwork

- **Fix: `--show-inodes` after a cache written without it** shows 0 for every
  directory (known issue since 1.7.0, in the troubleshooting page). Cache
  inode counts always, as atime already is.
- **Scan progress counters**: atomics in `src/progress.rs` (entries walked, entries
  `lstat`ed, current phase) that a caller can read while the scan runs.
  Replaces the opaque spinner with live counts, which matters most on long
  Lustre scans. Must stay inside the `perf` gate: relaxed atomics, no
  per-entry locking. They become the v2.0.0 library's progress events and the
  TUI's status bar.

### Memory in batch jobs

- **`--memory-limit auto`**: reads the cgroup memory limit (v1 and v2) and uses
  90% of it. Slurm enforces job memory with cgroups, so this is the right
  default inside a job, not just in containers. Without the flag, rudu warns
  when a cgroup limit is set and no `--memory-limit` was given.
- ~~**Adaptive concurrency under memory pressure**~~ *(dropped during
  implementation)*: capping in-flight `lstat` work above 80% of the limit
  would not lower peak memory. Memory grows with the number of entries the
  single-threaded walk has listed, and each `lstat` result is kept until the
  end; how many run at once changes how fast the scan gets there, not how
  much it holds. The existing steps stay: shed the cache and optional work at
  95%, stop with partial results at 100%.

### Network filesystems

- **Configurable retries**: `--retries N` and `--retry-delay MS` for the
  transient-`lstat` retry added in 1.8.0 (today fixed at 3 × 50/100/200 ms),
  settable in `~/.rudu.toml`. Extend it to directory listings that fail with
  the same transient errors.
- **`--count-only`**: inode counts per directory from `readdir` alone,
  using `d_type` as `rudu rm` already does, with no per-file `stat`. On Lustre
  a file `stat` asks the storage servers for its size; skipping it makes inode
  hunts (NCI enforces inode quotas) much faster. Sizes are then not reported.
  This replaces the planned `--stat-only`, which assumed rudu read blocks; it
  never did. *(Per-owner counts were dropped during implementation: an
  owner needs the `stat` this mode avoids.)*

### Comparing scans over time

- **`rudu diff OLD.json NEW.json`** (or `--compare OLD.json` on a scan): what
  grew, shrank, appeared or vanished, by directory and by owner. Works on
  Lustre and across nodes, and fits cron or a weekly batch job. This replaces
  `--watch`, which could not see in-place file growth (the cache's blind spot)
  and cannot use inotify on Lustre or NFS for changes made on other nodes.

### Content analysis (opt-in)

- **`rudu dupes PATH...`**: duplicate files. Groups by size from a normal
  metadata scan, then hashes only files that share a size (first and last
  blocks first, full hash only on a match). Reads data, so it is its own
  command with its own thread cap and a dry-run estimate of bytes to read.
- **File-type breakdown** in the summary and `--report`, by extension: no
  reads. Replaces magic-number detection, which would open every file.

### Deprecations for v2.0.0

Every flag that v2.0.0 changes prints a warning from v1.9.0 on, naming the
replacement (see v2.0.0 below). The compatibility policy requires at least one
minor release of warning.

**New dependencies:** a hash (`xxhash-rust` or `blake3`) for `rudu dupes`.

---

## v2.0.0 — Library & Clean CLI

*Theme: a stable library for other tools to build on, and a command line
cleaned of its historical quirks.*

### Library

- **Workspace split**: `rudu-core` (library) and the existing `rudu-hpc`
  package for the binary, still installing the `rudu` command. Check
  crates.io name availability before committing to `rudu-core`.
- **Decouple scanning from the CLI.** Today `scan_files_and_dirs` takes clap's
  `Args`, and the scan prints cache statistics and warnings with `eprintln!`.
  The library gets a `Scanner` builder (root, excludes, threads, cache,
  memory limit), reports through a progress/event callback (the 1.9.0
  counters), and returns typed errors. No library code writes to stderr.
- **Stable types**: `Scanner`, `ScanResult` (entries, totals, `partial`,
  `ScanErrors`), `Entry`, `Filters`, and the CSV/JSON row. Semver-guaranteed
  from 2.0.
- Documentation and examples for embedding: a report generator, a quota
  checker.
- **Integration point for extensions is the JSON output and the library**, not
  plugins (see below). JSON schema stays versioned; a v2 schema only if the
  breaking changes require it.

### CLI breaking changes (warned in v1.9.0)

Candidates, each to be confirmed when the deprecation lands:

- `--exclude` takes one value per flag. Today it takes several, so
  `--exclude x /data` swallows the path.
- `--show-files true|false` becomes `--no-files`.
- `--output FILE` without `--format` stops meaning CSV; the format follows
  the file extension or `--format`.
- Hidden experimental flags (`--threads-strategy`,
  `--memory-check-interval-ms`) are removed or made public.
- A migration guide ships with the release.

### Platforms

- **Linux and macOS are the supported platforms**, as now. Native Windows is
  not planned: `lstat`, `openat`/`unlinkat` (which `rudu rm`'s safety rests
  on), UIDs, `statfs` and signals are all Unix-specific. WSL works.
- A minimum supported Rust version (MSRV), tested in CI.

---

## v2.1.0 — Interactive TUI

*Theme: explore a large tree from a single scan, instead of re-running rudu
with different `--depth` and filters.* Deferred from v1.9.0 so that it is
built on the v2.0.0 library: it drives the `Scanner` and its progress
events like any other consumer, instead of reaching into the CLI's internals,
and it is the first real test of that API.

### Foundations

- **Tree index**: a parent → children index over the entries a scan returns,
  like the cache's `children_index`. Part of the `rudu-core` API, since
  anything that walks results by directory needs it.
- Scan progress comes from the v1.9.0 counters, through the library's event
  callback.

### The TUI

- `--interactive` opens a full-screen view built on `ratatui` + `crossterm`
  after (or while) the scan runs.
- Navigation: arrows to move, Enter to descend, Backspace to go up, `q` to quit.
- Sort by size, name, access age or modification time; toggle owner, inode,
  access and modified columns (all already in every scan result since 1.8.0).
- Live display filters: `--min-size`/`--max-size`, `--older-than`,
  `--modified-before`/`--modified-since`, reusing the library's `Filters` so
  the TUI and the CLI can never disagree.
- `/` searches by path fragment; `x` hides a directory from the view.
- `e` exports the current view to CSV or JSON through the shared row
  conversion, the same rows the CLI writes.
- Status bar: scan progress, memory, cache hits, and the `partial` / errors
  state from 1.8.0.

### Decisions

- **Hiding is a display filter.** `x` and the live filters hide rows; parent
  totals do not change, exactly like the CLI's display filters. `--exclude`
  (which prunes the walk) stays a scan-time option: changing it re-scans.
- **No deletion from the TUI.** `rudu rm` stays a command line you can read
  before running it. The TUI can *copy* an `rm` command line for the selection.
- **Terminal restore is mandatory**: on quit, panic (panic hook), and
  `SIGTERM` (batch walltime). Ctrl+C in raw mode arrives as a key and quits.
- **Feature `tui`, on by default**, and included in the release binaries
  (crossterm builds statically on musl). `--no-default-features` drops it. The
  release job records the binary-size difference.
- `interactive = true` is allowed in `~/.rudu.toml`.
- Tested with ratatui's `TestBackend`: key handling and rendering without a
  terminal.

**New dependencies:** `ratatui`, `crossterm` (feature `tui`).

---

## Under consideration (after v2.1.0)

Not scheduled; revisit when there is demand.

- **Cloud object storage sources** (`--source s3://…`, `gs://…`) for reports.
  The SDKs bring an async runtime and many dependencies, so this would be a
  separate optional binary or crate, never in the default build.
- **Compressibility estimates**: would read file contents. If ever, as a
  sampling option of `rudu dupes`-style opt-in analysis.

---

## What changed in this revision

| Former plan | Now | Why |
|---|---|---|
| v1.9.0 Interactive TUI | v2.1.0 | Built on the v2.0.0 library instead of CLI internals; HPC operations ship first |
| v1.10.0 HPC operations | v1.9.0 | Moved up with the TUI deferred |
| v1.10.0 magic-number file types | Extension-based breakdown | Magic numbers mean opening every file |
| v1.10.0 `--analyze-compression` | Under consideration | Reads all data; not a metadata tool's job |
| v1.10.0 duplicate detection in scans | `rudu dupes` command | Reads data, so must be explicit and separate |
| v1.10.0 cgroup limits (for containers) | `--memory-limit auto` | Slurm jobs are cgroups too: the main use |
| v1.10.0 dynamic thread scaling | Dropped (was: semaphore on in-flight work) | The rayon pool can't be resized, and concurrency doesn't drive peak memory |
| v1.10.0 NUMA pinning | Dropped | Scans wait on metadata servers, not memory bandwidth |
| v1.11.0 configurable timeouts/retries | v1.9.0 `--retries` | Builds on the fixed retry shipped in 1.8.0 |
| v1.11.0 `--stat-only` | v1.9.0 `--count-only` | rudu never reads blocks; the cost on Lustre is the `stat` |
| v1.11.0 per-mount thread limits | Dropped | Network filesystems are capped at 8 threads since 1.6.0 |
| v1.11.0 `--watch` | v1.9.0 `rudu diff` | Polling can't see in-place growth; inotify doesn't work across Lustre/NFS nodes |
| v1.11.0 `.so` plugins | Dropped; JSON + library instead | Static musl binaries can't `dlopen`; Rust has no stable ABI |
| v2.0.0 `rudu-lib` | `rudu-core` + decoupled `Scanner` | The real work is separating the scan from clap `Args` and stderr |
| v2.0.0 native Windows | Not planned | The Unix-only syscalls are the safety model, not a detail |
| v2.0.0 WASM target | Dropped | `wasm32-unknown-unknown` has no filesystem to scan |
| v2.0.0 cloud sources | Under consideration | Dependency weight; separate build if ever |

---

## Dependency Additions by Version

| Version | New dependencies |
|---------|-----------------|
| v1.5.0 | none (`chrono` was already a dependency) |
| v1.6.0 | `proptest` (dev) |
| v1.7.0 | none |
| v1.8.0 | `toml` |
| v1.9.0 | a hash crate for `rudu dupes` |
| v2.0.0 | none planned; workspace split |
| v2.1.0 | `ratatui`, `crossterm` (feature `tui`, default on) |

---

## Compatibility Policy

- **Patch releases** (v1.x.y): backwards-compatible bug fixes only.
- **Minor releases** (v1.x.0): new features; all v1.4.x CLI options remain valid through v1.x, and options added since keep their meaning. That covers `--profile` (performance timing, since v1.3.0) and `--older-than` (access age, since v1.5.0), which is why new features use new flag names.
- **Output formats**: CSV columns are only ever appended and JSON fields only added within a `schema_version`; ignore fields you don't recognise.
- **v2.0.0**: breaking changes are permitted. Each is preceded by a deprecation warning for at least one minor release (v1.9.0), and a migration guide ships with the release.
- **Cache files**: tied to the exact rudu version that wrote them. Any upgrade discards old caches and rescans once, so cache format changes never need a migration.
