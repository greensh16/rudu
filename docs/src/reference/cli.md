<!-- Generated from src/cli.rs by tests/cli_docs.rs. Do not edit by hand:
     run `RUDU_UPDATE_DOCS=1 cargo test --test cli_docs` instead. -->

# CLI reference

This document contains the help content for the `rudu` command-line program.

**Command Overview:**

* [`rudu`↴](#rudu)
* [`rudu rm`↴](#rudu-rm)
* [`rudu diff`↴](#rudu-diff)
* [`rudu dupes`↴](#rudu-dupes)

## `rudu`

A fast, parallel replacement for du, with incremental caching, memory limits, and access-age reporting for HPC scratch filesystems

**Usage:** `rudu [OPTIONS] [PATH]
       rudu <COMMAND>`

###### **Subcommands:**

* `rm` — Delete directory trees, or the files in them matching filters, in parallel
* `diff` — Compare two JSON scans: what grew, shrank, appeared or vanished
* `dupes` — Find duplicate files: identical contents under different names

###### **Arguments:**

* `<PATH>` — Path to scan (defaults to current directory)

  Default value: `.`

###### **Options:**

* `--depth <DEPTH>` — Limit output to directories up to N levels deep
* `--sort <SORT>` — Sort output by name or size

  Default value: `name`

  Possible values: `name`, `size`

* `--show-files <SHOW_FILES>` — Show individual files at the target depth (default: true; deprecated, use --no-files)

  Default value: `true`

  Possible values: `true`, `false`

* `--no-files` — Hide individual files; list directories only (replaces --show-files false)
* `--exclude <PATTERN>` — Exclude entries with matching names (e.g., '.git', 'node_modules')
* `--auto-exclude` — Also exclude common noise directories (.git, node_modules, target, __pycache__, tool caches)

   Off by default, because it changes totals so they no longer match `du`. The full list is printed to stderr when it is applied.

  Default value: `false`
* `--show-owner` — Show owner (username) of each file/directory

  Default value: `false`
* `--output <FILE>` — Write output to FILE instead of stdout (CSV unless --format says otherwise)
* `--format <FORMAT>` — Output format: table (terminal), csv, or json

   Defaults to `table` on stdout, or `csv` when --output is given, as before. `--format csv` or `--format json` without --output writes to stdout. `table` cannot be written to a file.

  Possible values:
  - `table`:
    Human-readable table on stdout
  - `csv`:
    CSV, one row per entry
  - `json`:
    One JSON document (schema in the user guide's JSON schema page)

* `--threads <N>` — Limit the number of CPU threads used (default: use all available)
* `--show-inodes` — Show inode usage (i.e., number of files/subdirectories in each dir)

  Default value: `false`
* `--count-only` — Count inodes per directory without reading any file's metadata

   Lists directories only and reports, for each, how many inodes it and everything beneath it use (as `du --inodes` does). No file is `stat`ed, which on Lustre spares a round trip to the storage servers per file, so it is much faster for chasing an inode quota. Sizes, owners and times are not available; `--sort size` sorts by count. Hard-linked files count once per link; the cache is not used.
* `--no-cache` — Disable caching and force a full rescan

  Default value: `false`
* `--cache-ttl <CACHE_TTL>` — Cache TTL in seconds (default: 604800 = 7 days)

  Default value: `604800`
* `--profile` — Enable performance profiling and show timing summary

  Default value: `false`
* `--memory-limit <MB|auto>` — Set memory usage limit in megabytes (MB), or `auto`

   `auto` uses 90% of the memory limit of the cgroup rudu runs in: the job's memory request under Slurm or PBS, or a container's limit.
* `--retries <N>` — Retries for a transient network-filesystem error (default: 3)

   Applies to reading an entry's metadata and to listing a directory, when they fail with a timeout, a stale NFS handle, or an interrupted call. Permission errors and missing files are never retried. 0 disables retries.

  Default value: `3`
* `--retry-delay <MS>` — Delay before the first retry in milliseconds; each later one doubles

  Default value: `50`
* `--show-atime` — Show last access time (atime) and access age in days

   For directories this reports the *oldest* entry in the subtree — the one that will be purged first — plus the bytes beneath it already past the `--purge-days` threshold.

  Default value: `false`
* `--purge-days <DAYS>` — Access-age threshold in days for "at risk" reporting (NCI /scratch: 100)

  Default value: `100`
* `--older-than <DAYS>` — Only show entries not accessed for at least DAYS days (implies --show-atime)

   A number of days, or a number with a unit: 100d, 2w, 3m (30 days), 1y (365 days).
* `--show-mtime` — Show last modification time; for directories, the newest in the subtree

  Default value: `false`
* `--modified-before <TIME>` — Only show entries last modified before TIME (implies --show-mtime)

   TIME is an age (36h, 7d, 2w, 3m = 90 days, 1y = 365 days) or a local date or time (2025-01-01, 2025-01-01T13:30). A directory counts as modified when anything beneath it was, so it is shown only if its whole subtree is older than TIME.
* `--modified-since <TIME>` — Only show entries modified at or after TIME (implies --show-mtime)

   Same TIME forms as --modified-before. A directory is shown when anything beneath it was modified since TIME. Give both flags for a window.
* `--types` — Summarise space by file type (extension) after the listing

   The largest types and their share of the scanned bytes, on stderr (and in `summary.types` with --format json). Judged by file name only: no file is opened.
* `--min-size <SIZE>` — Hide entries smaller than SIZE (e.g. 10MB, 1.5GiB, 4096)

   A display filter only: hidden entries still count toward their parent directories' totals, so the sizes shown stay correct. Units are decimal by default (KB/MB/GB = powers of 1000), matching the sizes rudu prints; use KiB/MiB/GiB for powers of 1024.
* `--max-size <SIZE>` — Hide entries larger than SIZE (e.g. 100MB, 2GiB)

   The upper-bound counterpart to `--min-size`, with the same units. A display filter only: hidden entries still count toward their parents' totals. Combine the two for a size band: `--min-size 1MB --max-size 10MB`.
* `--report <FILE>` — Write an HTML stocktake report to FILE instead of printing a table

   Scans every `--source` (or PATH, if no sources are given) and reports storage, inodes, and access age per owner and per source. Implies owner resolution; `--depth`, `--sort`, `--older-than`, and `--min-size` do not apply. `--purge-days` sets the "not accessed" threshold.
* `--compare <OLD.json>` — Compare this scan with an earlier JSON scan instead of listing it

   Prints what grew, shrank, appeared or vanished since OLD.json, in the --format chosen (table by default), like `rudu diff`. Only the rows this scan displays are compared, so match the earlier scan's --depth.
* `--source <[LABEL=]PATH>` — Data sources for --report: directories to scan, as PATH or LABEL=PATH

   Without a label, the directory's own name is used, so `--source /g/data/gb02 /g/data/if69` reports `gb02` and `if69`.
* `--report-title <TEXT>` — Title shown at the top of the --report page

  Default value: `Data Stocktake`
* `--preset <NAME>` — Apply the named preset from the config file (built in: hpc, dev)
* `--config <FILE>` — Read defaults from FILE instead of ~/.rudu.toml (or $RUDU_CONFIG)
* `--no-config` — Ignore the config file; use built-in defaults only

  Default value: `false`
* `--init-config` — Write a commented starter config file and exit

   Writes to --config FILE if given, else $RUDU_CONFIG, else ~/.rudu.toml. An existing file is never overwritten.

  Default value: `false`



## `rudu rm`

Delete directory trees, or the files in them matching filters, in parallel

A dry run unless --yes is given: it reports what would be removed and deletes nothing. Without filters each PATH is removed entirely, like `rm -rf`. With --older-than, --min-size or --max-size only matching files are removed and directories are kept (see --remove-empty-dirs).

Symlinks are removed, never followed, and the walk never crosses into another filesystem. Access ages always come from a fresh lstat, never the scan cache.

**Usage:** `rudu rm [OPTIONS] <PATH>...`

###### **Arguments:**

* `<PATH>` — Files or directories to remove (or to remove matching files from)

###### **Options:**

* `--yes` — Actually delete. Without it, nothing is removed
* `--older-than <DAYS>` — Only remove files not accessed for at least DAYS days (or 2w, 3m, 1y)
* `--modified-before <TIME>` — Only remove files last modified before TIME (7d, 3m, 2025-01-01, …)
* `--modified-since <TIME>` — Only remove files modified at or after TIME
* `--min-size <SIZE>` — Only remove files using at least SIZE on disk (e.g. 10MB, 1.5GiB)
* `--max-size <SIZE>` — Only remove files using at most SIZE on disk
* `--exclude <PATTERN>` — Never remove entries with matching names, or anything beneath them
* `--remove-empty-dirs` — With filters: also remove directories left empty (never PATH itself)
* `--list` — Print every path removed (or that would be) to stdout
* `--threads <N>` — Number of threads (default: all cores; 8 on network filesystems, however few cores)



## `rudu diff`

Compare two JSON scans: what grew, shrank, appeared or vanished

OLD and NEW are `rudu --format json` documents of the same tree, taken at different times (from cron or a batch job, say). Paths are matched relative to each scan's root, and only rows written to both can be compared, so use the same --depth for both scans. Largest change first. Scans taken with --count-only compare inode counts.

**Usage:** `rudu diff [OPTIONS] <OLD.json> <NEW.json>`

###### **Arguments:**

* `<OLD.json>` — The earlier scan (JSON)
* `<NEW.json>` — The later scan (JSON)

###### **Options:**

* `--limit <N>` — Show at most N changes, largest first (0 = all)

  Default value: `50`
* `--min-change <SIZE>` — Hide changes smaller than SIZE (e.g. 1GB; an inode count for --count-only scans)
* `--depth <N>` — Only show paths up to N levels below the root
* `--format <FORMAT>` — Output format: table (terminal), csv, or json

   Defaults to table, or with --output to json for a `.json` file and csv otherwise.

  Possible values:
  - `table`:
    Human-readable table on stdout
  - `csv`:
    CSV, one row per entry
  - `json`:
    One JSON document (schema in the user guide's JSON schema page)

* `--output <FILE>` — Write to FILE instead of stdout



## `rudu dupes`

Find duplicate files: identical contents under different names

Reads file contents, unlike every other rudu command, but as little as it can: only files sharing a size with another are opened, then compared on their first and last 4 KiB, and only files still matching are hashed in full. --estimate reports the most that would be read, without reading anything. Hard links are one file, not duplicates. Reports only; it never deletes.

**Usage:** `rudu dupes [OPTIONS] <PATH>...`

###### **Arguments:**

* `<PATH>` — Directories to search (together: a copy in one and its twin in another are found)

###### **Options:**

* `--min-size <SIZE>` — Ignore files smaller than SIZE (default: 1 byte; e.g. 1MB)
* `--exclude <PATTERN>` — Skip entries with matching names, and anything beneath them
* `--estimate` — Report how much would be read, and read nothing
* `--limit <N>` — Show at most N duplicate sets, most reclaimable first (0 = all)

  Default value: `50`
* `--format <FORMAT>` — Output format: table (terminal), csv, or json

  Possible values:
  - `table`:
    Human-readable table on stdout
  - `csv`:
    CSV, one row per entry
  - `json`:
    One JSON document (schema in the user guide's JSON schema page)

* `--output <FILE>` — Write to FILE instead of stdout
* `--threads <N>` — Threads reading files (default: up to 8; 4 on network filesystems)



