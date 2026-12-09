# Filtering by modification time

*Since 1.8.0.*

`--modified-before` and `--modified-since` show entries by when they were last
**changed**, the way [`--older-than`](access-age.md) shows them by when they
were last **read**:

```bash
rudu /g/data/ab12 --modified-before 1y --depth 2 --sort size   # untouched for a year
rudu ~/project --modified-since 2d                              # what changed recently
rudu /data --modified-since 2025-01-01 --modified-before 2025-07-01   # a window
```

Either flag turns on `--show-mtime`, which adds a `MODIFIED` column to the
table and fills the `mtime` and `mtime_unix` fields of
[CSV and JSON](output-formats.md). `--show-mtime` on its own shows the column
without filtering.

## Writing a time

| You write | It means |
|---|---|
| `36h` | 36 hours ago |
| `7d` | 7 days ago |
| `2w` | 14 days ago |
| `3m` | 90 days ago: a month is always 30 days |
| `1y` | 365 days ago |
| `2025-01-01` | midnight at the start of that day, local time |
| `2025-01-01T13:30` | that local time (`2025-01-01 13:30` and seconds work too) |
| `2025-01-01T13:30:00Z` | RFC 3339, with `Z` or an offset such as `+10:00` |

Ages count back from the moment the run starts. Months and years are fixed
lengths, not calendar months, so `3m` means the same thing on every date.

A bare number such as `--modified-before 7` is rejected: it could be days,
hours or a year. `--older-than` still takes a bare number of days, as it always
has, and now also accepts `100d`, `2w`, `3m` and `1y`.

`--modified-before` keeps entries changed strictly **before** the time, and
`--modified-since` those changed **at or after** it, so for the same time every
entry matches exactly one of the two.

## Directories

A directory's modification time, as rudu reports it, is the **newest** change
anywhere inside it, its own included. A directory's own mtime changes when a
file is created, renamed or deleted in it, so a deletion counts as a change
even though no remaining file shows it.

That gives each flag a useful meaning for directories:

- **`--modified-before 1y`** shows a directory only if *nothing* inside it
  changed in the last year: the whole tree is idle and could be archived as
  one. An old file inside an otherwise busy directory is still shown on its
  own.
- **`--modified-since 7d`** shows every directory on the path to something
  that changed this week, so you can follow it down with `--depth`.

This is the opposite rollup to access age, where a directory reports its
*oldest* file, because the questions differ: a purge is decided by the stalest
file, whether a tree is idle by its freshest one.

## Totals never change

Like the [size filters](size-filters.md), these only choose which rows are
printed. A hidden entry still counts towards its parents' sizes, so every size
shown still matches `du`.

## With `rudu rm`

[`rudu rm`](rm.md) takes the same two flags, to delete only files modified
before or since a time. There a file whose modification time can't be read is
never deleted.

## Cache

Modification times are restored from the [cache](caching.md) like everything
else, so a cached run reports the same values. The cache's one blind spot
applies here too: a file edited in place, without being created or renamed,
changes no directory, so a cached run can show its old mtime until the cache
expires. Use `--no-cache` when that matters.
