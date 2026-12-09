# Stocktake reports

`--report` scans one or more data sources and writes a single self-contained
HTML page. The page answers three questions: who owns the data, how much of it
hasn't been accessed in `--purge-days` days (default 100), and who is using the
inodes.

```bash
rudu --report gadi_stocktake.html \
     --source /g/data/gb02 /g/data/if69 /g/data/fy29 \
     --report-title "Gadi Data Stocktake"
```

Open the file in any browser. It doesn't need a server or an internet
connection, so you can copy it off the cluster or email it.

## What's on the page

- Summary tiles: total storage, inodes, owners, and how much is past the
  access-age threshold.
- One bar per source, split by access age.
- A per-owner chart that can show storage or inodes, coloured by source or by
  access age, with a search box.
- The 20 file types (by extension) using the most space, across all sources.
  Judged by name only; no file is opened. *Since 1.9.1.*
- A sortable table with every owner and source.

## Sources

Each `--source` is a directory to scan, written as `PATH` or `LABEL=PATH`:

```bash
--source /g/data/gb02 /g/data/if69          # labelled gb02 and if69
--source climate=/g/data/gb02 obs=/g/data/if69
```

Without a label, the directory's own name is used. Labels must be unique.
Every source is checked before any scanning starts, so a typo fails straight
away rather than after an hour. With no `--source`, the positional `PATH` is
the only source.

## What counts

- **Storage** is the disk usage of files (the same numbers as the scan), added
  up per owner.
- **Inodes** are files plus directories.
- **Not accessed** means files whose access time is at least `--purge-days`
  old. See [Access age](access-age.md) for how accurate that is.
- A file with several hard links is counted once, even across sources.

`--exclude`, `--threads`, `--memory-limit`, `--purge-days` and the cache all
apply as usual. `--depth`, `--sort`, `--older-than`, `--min-size`,
`--max-size` and `--format` don't apply to reports. `--report` can't be
combined with `--output`.

## Running a big stocktake

Sources are scanned one after another, and only their per-owner totals are
kept. Memory use is therefore that of the largest source, not all of them
together. On a cluster, run large stocktakes as a batch job rather than on a
login node. See [Running on HPC systems](hpc.md#a-stocktake-as-a-pbs-job) for
an example job script.
