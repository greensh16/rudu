# CSV and JSON output

`--format` chooses between the terminal `table` (the default), `csv` and
`json`. `--output FILE` writes to a file instead of stdout.

```bash
rudu /data --output usage.csv                  # CSV file (--output alone means CSV)
rudu /data --format csv | head                 # CSV on stdout
rudu /data --format json --output usage.json   # JSON file
rudu /data --format json --depth 1 | jq '.summary.total_bytes'
```

`table` can't be written to a file. Asking for `--format table --output FILE`
is an error, rather than quietly writing CSV.

The banner, cache statistics, warnings and access-age summary go to stderr, so
stdout always holds clean CSV or JSON. (The exception is `--profile`, which
prints to stdout. Leave it off when you're piping.)

## CSV

One row per displayed entry, always with the same columns:

```console
$ rudu project --depth 1 --format csv
entry_type,size_bytes,size_human,owner,path,inodes,atime,atime_unix,age_days,at_risk_bytes,mtime,mtime_unix
DIR,3416064,3.42 MB,,project,,,,,,,
DIR,12288,12.29 kB,,project/config,,,,,,,
DIR,3371008,3.37 MB,,project/data,,,,,,,
...
```

| Column | Contents |
|--------|----------|
| `entry_type` | `DIR` or `FILE` |
| `size_bytes` | Disk usage in bytes. Use this column for arithmetic. |
| `size_human` | The same size, formatted as in the table |
| `owner` | Username, with `--show-owner` |
| `path` | The full path, starting with the `PATH` you gave. The table shows paths relative to it instead. |
| `inodes` | Entries directly inside a directory, with `--show-inodes` |
| `atime`, `atime_unix`, `age_days` | Last access as a date, Unix time and age in days, with `--show-atime` |
| `at_risk_bytes` | Directories only: bytes beneath past `--purge-days`, with `--show-atime` |
| `mtime`, `mtime_unix` | Last modification as `YYYY-MM-DD HH:MM` and Unix time, with `--show-mtime`. For a directory, the newest anywhere beneath it. *Since 1.8.0* |

Columns whose flag wasn't given are left empty. They aren't dropped, so
scripts can rely on the column order. (1.8.0 appended the two `mtime`
columns at the end; earlier columns kept their positions.)

The same filters apply as for the table: `--depth`, `--sort`, `--min-size`,
`--max-size`, `--older-than`, `--modified-before`, `--modified-since` and
`--no-files`.

With `--count-only` (see [Counting inodes](inodes.md)) the size columns are
empty and `inodes` holds each directory's recursive count.

## JSON

`--format json` writes one document with three parts:

- `scan_info`: how the scan was run (root, rudu version, time, every filter).
- `entries`: exactly the CSV rows, as objects with the same field names.
- `summary`: totals for the **whole** scan, before display filters, including
  the access-age breakdown when `--show-atime` is on, and an `errors` block
  counting entries that could not be read.

## Partial results

If a scan is stopped early, its output is still written, and marked:

- **Ctrl+C or `SIGTERM`** stops the walk, finishes the entries already found,
  writes the table, CSV, JSON or report, and exits with status 130 (Ctrl+C) or
  143 (`SIGTERM`). A second Ctrl+C exits immediately, writing nothing.
- **`--memory-limit`** stops the scan when the limit is reached (exit status 0).

Either way the cache is not saved, a note goes to stderr, and in JSON
`summary.partial` is `true` (with `summary.interrupted` telling the two apart).
Every total is then a lower bound.

Entries rudu could not read — a directory without read permission, a file
that vanished mid-scan — are counted separately. A one-line warning goes to
stderr after the output, and JSON has the counts and the first 20 errors in
`summary.errors`. Their contents are missing from the totals.

```bash
# Biggest directories one level down
rudu /g/data/ab12 --format json --depth 1 --sort size \
  | jq -r '.entries[] | select(.entry_type == "DIR") | "\(.size_human)\t\(.path)"'

# How much is past the purge threshold?
rudu /scratch/ab12 --format json --show-atime | jq '.summary.access_age'
```

The full field list and compatibility rules are in the
[JSON schema](../reference/json-schema.md).
