# Filtering by size

`--min-size` hides entries smaller than a threshold, and `--max-size` hides
entries larger than one:

```console
$ rudu project --min-size 100KB --sort size
[DIR]  3.42 MB
[DIR]  3.37 MB                 data
[DIR]  3.31 MB                 data/raw
[FILE] 2.40 MB                 data/raw/run02.nc
[FILE] 901.12 kB               data/raw/run01.nc
```

## Totals never change

These flags only choose which rows are printed. A hidden entry still counts
towards its parent directories' sizes, so every size that is shown stays
correct and still matches `du`. In the example above, the root is `3.42 MB`
with or without the filter. The small files it hides are still in that number.

## How the two flags behave on directories

- **`--min-size`** applies to directories too, and it can't hide anything you
  wanted. A directory's size is the total of everything inside it. If the
  directory is below the threshold, so is everything in it.
- **`--max-size`** can hide a large directory and still show small files
  inside it. That is usually what you want when looking for small files.

Use them together to select a band of sizes. For example, to find the many
small files that use up an inode quota:

```bash
rudu /g/data/ab12 --max-size 100KB --sort size
rudu /project --min-size 1MB --max-size 10MB
```

They combine with `--depth`, `--exclude` and `--older-than`. An entry has to
pass all of them to be shown.

## Units

A bare number is a count of bytes. Suffixes are case-insensitive and can be
fractional, such as `1.5GB`.

| Suffix | Base | Example |
|--------|------|---------|
| `B`, `KB`, `MB`, `GB`, `TB`, `PB` (or `K`, `M`, `G`, `T`, `P`) | 1000 | `10MB` = 10,000,000 bytes |
| `KiB`, `MiB`, `GiB`, `TiB`, `PiB` | 1024 | `1GiB` = 1,073,741,824 bytes |

Decimal is the default because rudu *prints* sizes in decimal units. That way
`--min-size 819kB` matches the `819.20 kB` row you just read. Use the `iB`
forms when you think in powers of 1024.

A value rudu can't parse is an error, rather than being treated as zero and
silently showing everything:

```console
$ rudu . --min-size "10 flurbs"
error: invalid value '10 flurbs' for '--min-size <SIZE>': invalid size
'10 flurbs': unknown unit 'flurbs' (expected B, KB, MB, GB, TB, PB, or the
1024-based KiB, MiB, GiB, TiB, PiB)
```
