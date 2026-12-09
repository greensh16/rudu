# Access age and scratch purges

Many HPC scratch filesystems delete files that nobody has *read* for some
number of days. On NCI's Gadi, `/scratch` uses 100 days, which is also rudu's
default. rudu can show how close your data is to that deadline, and what the
purge will remove.

```bash
rudu /scratch/ab12/$USER --show-atime --sort size     # how close to the purge?
rudu /scratch/ab12/$USER --older-than 100 --sort size # what it will take
```

## Reading the columns

```console
$ rudu /scratch/ab12/$USER --show-atime --sort size
       SIZE                    LAST ACCESS        AT RISK (>=100d) PATH
[DIR]  2.15 MB                 2026-01-01  250d   1.84 MB (86%)
[DIR]  1.23 MB                 2026-01-01  250d   1.23 MB (100%)   cold
[FILE] 819.20 kB               2026-03-02  190d                    cold/run2019.nc
[DIR]  716.80 kB               2026-04-11  150d   614.40 kB (86%)  mixed
[FILE] 614.40 kB               2026-04-11  150d                    mixed/stale.nc
[DIR]  204.80 kB               2026-09-06    2d   -                hot
```

- **For a file**, `LAST ACCESS` is its own access time (atime) and age in
  days.
- **For a directory**, it is the *oldest* file anywhere beneath it, which is
  the one that will be purged first. `cold` showing `250d` means something
  inside it is 150 days past the policy. A directory with no files in it shows
  `-`. Its own access time is no use, because rudu's scan has just read it.
- **`AT RISK`** is how many bytes beneath a directory belong to files already
  past the threshold, and what share of the directory that is. Everything in
  `cold` will be purged, and `mixed` loses 86% of its bytes but keeps one
  recently read file.

## The summary

A summary of the whole scan is printed to **stderr**. It still appears when you
pipe the table into `less` or `grep`, and it never ends up in a CSV file:

```text
--- Access age summary (policy: 100 days) ---
  <30d        307.20 kB  ( 14.3%)          2 files
  30-90d            0 B  (  0.0%)          0 files
  90-100d           0 B  (  0.0%)          0 files
  >=100d        1.84 MB  ( 85.7%)          3 files  <-- purgeable
  oldest access: 250 days ago
```

## `--older-than`: only what's at risk

`--older-than DAYS` turns on `--show-atime` and keeps only entries at least
DAYS old. For a directory, that means something beneath it is that old. So it
works well with `--depth` for drilling down:

```bash
rudu /scratch/ab12/$USER --older-than 100 --depth 1 --sort size
rudu /scratch/ab12/$USER/model_runs --older-than 100 --depth 2 --sort size
```

The summary on stderr still covers the whole scan, not just the rows shown.

## Other policies

`--purge-days` sets the threshold used for `AT RISK` and the summary:

```bash
rudu /scratch/proj --show-atime --purge-days 30      # a 30-day policy
rudu /scratch/proj --older-than 30 --purge-days 30   # and what it takes
```

## Saving an audit

```bash
rudu /scratch/ab12/$USER --show-atime --output access-audit.csv
```

This fills the `atime`, `atime_unix`, `age_days` and `at_risk_bytes` columns.
See [CSV and JSON output](output-formats.md). For a whole group or several
projects, a [stocktake report](reports.md) is usually more useful.

## How accurate is it?

- **Cached access times can be older than the truth, never newer.** Reading a
  file updates its atime but not its directory's modification time, so rudu's
  cache can't tell it was read. Access times only move forward, so a stale
  value *over*-states how old data is. rudu may warn you about a file that was
  actually read last week, but it will never report at-risk data as safe. Use
  `--no-cache` when you need exact values.
- **Running rudu doesn't protect your data.** Walking a tree updates
  *directory* access times, not file ones, and purges go by file atime.
- **`noatime` mounts** never update access times, so the numbers mean nothing
  there (and neither does any purge policy). `relatime`, the usual Linux
  default, updates atime at least once a day, which is accurate enough here.
- **Hard links** count once per link name in `AT RISK` but once per file in
  directory totals. `AT RISK` is therefore capped at the directory's size.
- To *delete* by access age, `rudu rm --older-than` always reads fresh access
  times and never uses the cache. See [Deleting data](rm.md).
