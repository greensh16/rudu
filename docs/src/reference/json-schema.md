# JSON Output Schema

`rudu --format json` writes one JSON document, to stdout or to `--output FILE`.

```bash
rudu /scratch/ab12 --format json --show-atime > scan.json
rudu /scratch/ab12 --format json --output scan.json
```

The document has three blocks:

| Block | Contents |
|---|---|
| `scan_info` | How the scan was run: root, version, time, and every display filter |
| `entries` | The rows that were displayed — exactly the rows, order, and fields of the CSV output |
| `summary` | Totals over the **whole** scan, before display filters |

Like the CSV, `entries` is affected by `--depth`, `--min-size`, `--max-size`,
`--older-than`, `--modified-before`, `--modified-since`, `--no-files`, and
`--sort`. `summary` is not: it describes
everything that was scanned, so `summary.total_bytes` is the same whatever you
chose to display. Everything outside the document (the banner, cache statistics,
warnings) goes to stderr, so stdout is always valid JSON.

## Example

```json
{
  "scan_info": {
    "schema_version": 1,
    "rudu_version": "1.8.0",
    "root": "/scratch/ab12/cold",
    "generated": "2026-10-03T06:59:39+00:00",
    "generated_unix": 1791010779,
    "show_atime": true,
    "purge_days": 100,
    "show_mtime": true,
    "count_only": false,
    "filters": {
      "depth": 0,
      "show_files": true,
      "min_size": null,
      "max_size": null,
      "older_than": null,
      "modified_before": { "spec": "1y", "unix": 1759474779 },
      "modified_since": null,
      "exclude": [".git"]
    }
  },
  "entries": [
    {
      "entry_type": "DIR",
      "size_bytes": 1228800,
      "size_human": "1.23 MB",
      "owner": null,
      "path": "/scratch/ab12/cold",
      "inodes": null,
      "atime": "2026-01-01",
      "atime_unix": 1767243060,
      "age_days": 275,
      "at_risk_bytes": 1228800,
      "mtime": "2025-06-30 14:02",
      "mtime_unix": 1751292120
    }
  ],
  "summary": {
    "total_bytes": 1228800,
    "files": 3,
    "dirs": 1,
    "cache_hits": 0,
    "cache_total": 0,
    "partial": false,
    "interrupted": false,
    "entries_shown": 1,
    "access_age": {
      "buckets": [
        { "label": "<30d", "bytes": 0, "files": 0 },
        { "label": "30-90d", "bytes": 0, "files": 0 },
        { "label": "90-100d", "bytes": 0, "files": 0 },
        { "label": ">=100d", "bytes": 1228800, "files": 3 }
      ],
      "total_bytes": 1228800,
      "at_risk_bytes": 1228800,
      "at_risk_files": 3,
      "oldest_days": 275,
      "unknown_files": 0
    },
    "errors": {
      "count": 0,
      "permission_denied": 0,
      "not_found": 0,
      "other": 0,
      "lstat_retries": 0,
      "read_dir_retries": 0,
      "samples": []
    },
    "types": null
  }
}
```

## `scan_info`

| Field | Type | Notes |
|---|---|---|
| `schema_version` | integer | Currently `1`. Incremented on any incompatible change to this document |
| `rudu_version` | string | Version of rudu that wrote it |
| `root` | string | The scanned path, as given on the command line |
| `generated` | string | Reference time for all ages, RFC 3339, UTC |
| `generated_unix` | integer | The same instant in Unix seconds |
| `show_atime` | boolean | Whether the access-age fields are populated |
| `purge_days` | integer \| null | The `--purge-days` threshold; `null` unless `show_atime` |
| `show_mtime` | boolean | Whether the modification-time fields are populated (`--show-mtime`, or either `--modified-*` filter). *Since 1.8.0* |
| `count_only` | boolean | `--count-only`: rows are directories only, `inodes` holds each one's recursive inode count, and sizes are `null`. *Since 1.9.0* |
| `filters.depth` | integer \| null | `--depth` |
| `filters.show_files` | boolean | `false` with `--no-files` (or the deprecated `--show-files false`) |
| `filters.min_size` | integer \| null | `--min-size`, in bytes |
| `filters.max_size` | integer \| null | `--max-size`, in bytes |
| `filters.older_than` | integer \| null | `--older-than`, in days (a `3m` on the command line is `90` here) |
| `filters.modified_before` | `{spec, unix}` \| null | `--modified-before`: as written, and the cutoff it resolved to. *Since 1.8.0* |
| `filters.modified_since` | `{spec, unix}` \| null | `--modified-since`, likewise. *Since 1.8.0* |
| `filters.exclude` | string[] | `--exclude` patterns, plus the `--auto-exclude` list when given |

## `entries[]`

Identical to the CSV columns (`rudu --output file.csv`), in the same order; absent values
are `null` rather than empty strings.

| Field | Type | Notes |
|---|---|---|
| `entry_type` | `"DIR"` \| `"FILE"` | Symlinks and special files are `FILE` |
| `size_bytes` | integer \| null | Disk usage (`st_blocks × 512`). For a directory, its whole subtree, hard links counted once. `null` only with `count_only` |
| `size_human` | string \| null | e.g. `"1.23 MB"` (decimal units). `null` only with `count_only` |
| `owner` | string \| null | `null` unless `--show-owner` |
| `path` | string | Full path, starting with `scan_info.root` |
| `inodes` | integer \| null | Directories only; `null` unless `--show-inodes` (direct children) or `count_only` (the directory and everything beneath it) |
| `atime` | string \| null | `YYYY-MM-DD`, local time; `null` unless `show_atime`. For a directory, its oldest leaf |
| `atime_unix` | integer \| null | Same, in Unix seconds |
| `age_days` | integer \| null | Whole days between `atime_unix` and `generated_unix` |
| `at_risk_bytes` | integer \| null | Directories only, with `show_atime`: bytes beneath it at or past `purge_days` |
| `mtime` | string \| null | `YYYY-MM-DD HH:MM`, local time; `null` unless `show_mtime`. For a directory, the **newest** modification in its subtree, its own included. *Since 1.8.0* |
| `mtime_unix` | integer \| null | Same, in Unix seconds. *Since 1.8.0* |

## `summary`

| Field | Type | Notes |
|---|---|---|
| `total_bytes` | integer \| null | Disk usage of the scan root — what `du -s` reports. `null` only with `count_only` |
| `total_inodes` | integer | Only with `count_only`: inodes used by the root and everything beneath it — what `du --inodes -s` reports. *Since 1.9.0* |
| `files` | integer | Leaf entries scanned (files, symlinks, special files) |
| `dirs` | integer | Directories scanned, including the root |
| `cache_hits` | integer | Directories restored from cache |
| `cache_total` | integer | Directories checked against the cache |
| `partial` | boolean | `true` if the scan stopped early — `--memory-limit`, or an interrupt: every total is then a lower bound |
| `interrupted` | boolean | `true` if Ctrl+C or `SIGTERM` stopped the scan. *Since 1.8.0* |
| `entries_shown` | integer | Length of `entries` |
| `access_age` | object \| null | `null` unless `show_atime`; see below |
| `errors` | object | Entries that could not be read; see below. *Since 1.8.0* |
| `types` | `{ext, files, bytes}[]` \| null | `null` unless `--types`: bytes and files by extension, largest first, the 15 largest then `(other)`; files with no extension are `(none)`. Hard links counted once. *Since 1.9.0* |

`access_age` is the same breakdown rudu prints to stderr with `--show-atime`:

| Field | Type | Notes |
|---|---|---|
| `buckets[]` | `{label, bytes, files}` | Age bands derived from `purge_days`; the last is `>=purge_days` |
| `total_bytes` | integer | Bytes in leaves with a readable atime |
| `at_risk_bytes` | integer | Bytes in leaves at or past `purge_days` |
| `at_risk_files` | integer | Leaves at or past `purge_days` |
| `oldest_days` | integer \| null | Age of the single oldest leaf |
| `unknown_files` | integer | Leaves whose atime could not be read (not counted above) |

These count each hard link separately, unlike `total_bytes`.

`errors` accounts for everything rudu could not read. Their contents are
missing from every total, so a non-zero `count` means the numbers are low:

| Field | Type | Notes |
|---|---|---|
| `count` | integer | All errors; the sum of the next three |
| `permission_denied` | integer | Unreadable directories or entries |
| `not_found` | integer | Entries that vanished between being listed and read — a tree changing under the scan |
| `other` | integer | Any other I/O error |
| `lstat_retries` | integer | Transient `lstat` failures that were retried (see [Running on HPC systems](../guide/hpc.md)), whether or not the retry succeeded |
| `read_dir_retries` | integer | Directory listings retried after a transient failure. *Since 1.9.0* |
| `samples[]` | `{path, operation, kind, message}` | The first 20 errors. `operation` is `read_dir` or `lstat`; `kind` is `permission_denied`, `not_found` or `io` |

## Reading it

```bash
# Biggest directories one level down
rudu /data --format json --depth 1 --no-files \
  | jq -r '.entries[] | [.size_human, .path] | @tsv' | sort -h

# How much is past the purge threshold?
rudu /scratch/ab12 --format json --show-atime --depth 0 \
  | jq '.summary.access_age.at_risk_bytes'
```

```python
import json, subprocess

doc = json.loads(subprocess.run(
    ["rudu", "/data", "--format", "json", "--show-atime"],
    capture_output=True, text=True, check=True).stdout)

if doc["summary"]["partial"]:
    print("warning: scan was cut short; numbers are a lower bound")
if doc["summary"]["errors"]["count"]:
    print("warning: some entries could not be read")
files = [e for e in doc["entries"] if e["entry_type"] == "FILE"]
```

## Compatibility

Within `schema_version` 1, fields may be **added** but are never removed,
renamed, or retyped. Ignore fields you don't recognise. (The size fields became
nullable in 1.9.0, but are `null` only in `--count-only` documents, which did
not exist before; every other document is unchanged.)

`rudu diff` and `--compare` read these documents back; see
[Comparing scans over time](../guide/comparing-scans.md).
