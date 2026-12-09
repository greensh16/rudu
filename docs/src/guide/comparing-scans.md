# Comparing scans over time

*Since 1.9.1.*

"What filled up the project since last week?" Save a JSON scan now, another
later, and compare them:

```bash
rudu /g/data/ab12 --depth 3 --format json --output 2026-12-01.json
# ... a week later ...
rudu /g/data/ab12 --depth 3 --format json --output 2026-12-08.json
rudu diff 2026-12-01.json 2026-12-08.json
```

```console
Old: 2026-12-01.json (2026-12-01 02:00)
New: 2026-12-08.json (2026-12-08 02:00)
Total: 41.20 TB -> 44.85 TB (+3.65 TB)

       CHANGE       OLD          NEW          STATUS  PATH
[DIR]  +3.65 TB     41.20 TB     44.85 TB     grew    .
[DIR]  +3.10 TB     9.80 TB      12.90 TB     grew    runs
[DIR]  +2.95 TB     -            2.95 TB      new     runs/exp42
[DIR]  -410.00 GB   410.00 GB    -            gone    scratch-copy
...
```

Every path present in either scan is listed as **new**, **gone**, **grew** or
**shrank**, largest change first; unchanged paths are left out. Paths are
matched relative to each scan's root, so it does not matter where the tree was
mounted or which directory the scan ran from.

Or skip the second file and compare a fresh scan straight away:

```bash
rudu /g/data/ab12 --depth 3 --compare 2026-12-01.json
```

## Options

| Flag | Effect |
|------|--------|
| `--limit N` | Show the N largest changes (default 50; `0` shows all). `--compare` shows 50 in a terminal and all in a file. |
| `--min-change SIZE` | Hide changes smaller than SIZE, e.g. `10GB`. |
| `--depth N` | Only paths up to N levels below the root. |
| `--format table\|csv\|json`, `--output FILE` | As for scans. With `--output` alone, a `.json` file gets JSON and anything else CSV. |

When both scans were taken with `--show-owner` and list files, the table ends
with the change **by owner**.

## What can be compared

Only rows that were written to a scan can be compared. Rows below either
scan's `--depth`, and files when either scan used `--no-files`, are left out of
the comparison rather than shown as new or gone. Other display filters
(`--min-size`, `--older-than`, …) hide rows that would then *look* new or
gone, so rudu warns when a scan used one. For scans you mean to compare, use
`--depth` alone.

Two `--count-only` scans compare inode counts instead of bytes. A count-only
scan can't be compared with a full one.

## Why not a filesystem watcher?

On Lustre and NFS a watcher (inotify) sees only changes made on the node it
runs on, not those written by jobs elsewhere, and rudu's cache cannot see a
file growing in place. Two scans see everything. A weekly cron or batch job
that saves a dated JSON file is cheap, especially with the
[cache](caching.md):

```bash
#!/bin/bash
#SBATCH --time=01:00:00 --mem=4G --cpus-per-task=4
today=$(date +%F)
rudu /g/data/ab12 --depth 3 --memory-limit auto \
    --format json --output "$HOME/usage/$today.json"
last=$(ls "$HOME"/usage/*.json | tail -2 | head -1)
rudu diff "$last" "$HOME/usage/$today.json" --limit 20
```
