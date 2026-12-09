# Deleting data with `rudu rm`

`rudu rm` deletes in parallel. On large trees on parallel filesystems it is
several times faster than `rm -rf`. It can also delete only the files older or
larger than a threshold.

> **It is a dry run unless you pass `--yes`.** Without `--yes` it does the same
> walk, but only counts (and with `--list`, prints) what it would delete.

```bash
rudu rm /scratch/ab12/old_run                          # how much would go?
rudu rm --yes /scratch/ab12/old_run                    # delete it all
rudu rm --list --older-than 90 /scratch/ab12 > doomed  # review a purge first...
rudu rm --yes --older-than 90 /scratch/ab12            # ...then do it
rudu rm --yes --min-size 1GB --exclude keep /data/tmp  # big files, never under keep/
```

## Two modes

**Without filters**, each PATH is removed entirely, the same as `rm -rf PATH`.

**With `--older-than`, `--modified-before`, `--modified-since`, `--min-size`
or `--max-size`**, only
*files* (including symlinks, sockets and so on) that match every filter are
removed. Directories are kept, and so are the PATHs themselves. Add
`--remove-empty-dirs` to also remove directories that are empty afterwards.

| Flag | Effect |
|------|--------|
| `--yes` | Actually delete. |
| `--older-than DAYS` | Only files not accessed for at least DAYS days. `2w`, `3m` (90 days) and `1y` work too. |
| `--modified-before TIME`, `--modified-since TIME` | Only files last modified before, or at or after, TIME: an age such as `7d` or `1y`, or a date such as `2025-01-01` (see [Filtering by modification time](modification-time.md)). A file whose mtime can't be read is never removed. |
| `--min-size SIZE`, `--max-size SIZE` | Only files using at least or at most SIZE on disk. Units are as in [Filtering by size](size-filters.md). |
| `--exclude PATTERN` | Never touch matching entries or anything beneath them. Patterns work as in [Excluding](excluding.md). |
| `--remove-empty-dirs` | With filters: also remove directories left empty. A PATH itself is never removed. |
| `--list` | Print every path removed, or that would be removed, to stdout. The summary goes to stderr. |
| `--threads N` | Override the thread count (see below). |

Scanning flags like `--depth` or `--sort` don't apply to `rudu rm`, and mixing
them in is an error.

## Safety rails

- **Refused before anything is deleted:** `/`, `.`, `..`, paths that don't
  exist, and overlapping paths (such as `a` and `a/b`).
- **Symlinks are removed, never followed**, including a symlink given as a
  PATH. rudu works relative to open directory handles (`openat`/`unlinkat`), so
  even a directory swapped for a symlink in the middle of a run can't redirect
  deletion somewhere else.
- **It never crosses into another filesystem.** Mount points are skipped and
  reported.
- **Access ages are always read fresh** with `lstat`, never from the scan
  cache. A cached age can be older than the truth. That's acceptable for a
  report, but not for deciding what to delete. Access ages are still only as
  good as the filesystem's atime updates (see
  [Access age](access-age.md#how-accurate-is-it)).
- **Errors don't stop the run.** For example, permission-denied entries are
  reported and the rest continues. The exit status is non-zero if anything
  couldn't be removed.

## Threads

Without `--threads`, `rudu rm` uses all cores on local filesystems. On network
filesystems (Lustre, NFS, GPFS and so on) it uses **8 threads, however few cores
you have**. Deleting there waits on the metadata server, not the CPU. On Gadi
`/scratch` with a single core, deleting 100,000 files took:

| | Time |
|---|---|
| `rm -rf` | 20.2 s |
| `rudu rm`, 2 threads | 10.9 s |
| `rudu rm`, 4 threads | 6.3 s |
| `rudu rm`, 8 threads | 4.6 s (4.4× faster) |
| `rudu rm`, 16 threads | 4.5 s |

## Why a real run reports no bytes

When you delete without filters, rudu doesn't `stat` each file, because the
directory listing already says what each entry is. On Lustre that saves a round
trip to an object server for every file. A real unfiltered run therefore
reports counts, not bytes freed. The dry run, and any filtered run, does report
bytes.

## A safe routine

1. Run without `--yes` and check the totals.
2. For a filtered delete, add `--list > to-delete.txt` and look through it.
3. Run the same command again with `--yes`.
