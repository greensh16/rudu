# Scanning and reading the output

```bash
rudu [OPTIONS] [PATH]
```

rudu walks `PATH`, which defaults to the current directory, on all CPU cores.
Each file's disk usage is read with `lstat` and added up into its directories.
Only one directory is scanned per run. To scan several at once, use a
[stocktake report](reports.md).

## Reading the table

```console
$ rudu project --depth 2 --sort size
[DIR]  3.42 MB
[DIR]  3.37 MB                 data
[DIR]  3.31 MB                 data/raw
[DIR]  45.06 kB                data/cache
[DIR]  20.48 kB                src
[DIR]  16.38 kB                src/model
[DIR]  16.38 kB                data/logs
[DIR]  12.29 kB                config
[FILE] 8.19 kB                 config/settings.toml
[DIR]  8.19 kB                 docs
[FILE] 4.10 kB                 docs/README.md
```

- **`[DIR]` and `[FILE]`** give the entry type. Symlinks, sockets, FIFOs and
  device nodes are listed as `[FILE]`.
- **Size** is disk usage, not apparent size: the blocks actually allocated
  (`st_blocks × 512`), the same as `du`. A 3-byte file on a 4 KiB-block
  filesystem shows as `4.10 kB`, and sparse or compressed files can show less
  than their length.
- **Units are decimal** (kB = 1000 bytes, MB = 1000² bytes), so `du -h` (which
  uses 1024) will show slightly smaller numbers for the same bytes.
- **A directory's size** includes everything beneath it, plus its own
  directory blocks.
- **The path** is relative to `PATH`. The first row, with an empty path, is
  `PATH` itself.

### Things that match `du`

- Symlinks are never followed. A symlink counts as its own small size.
- A file with several hard links counts once towards the totals, although every
  link name is still listed.
- The walk includes everything, including hidden files. Nothing is skipped
  unless you ask (see [Excluding](excluding.md)).

## Limiting and ordering the output

| Flag | Effect |
|------|--------|
| `--depth N` | Only show entries up to N levels below `PATH`. Deeper entries are still counted in their parents' sizes. |
| `--sort size` | Largest first. The default is `--sort name`. |
| `--show-files false` | Show directories only. |
| `--min-size SIZE`, `--max-size SIZE` | Hide entries outside a size range (see [Filtering by size](size-filters.md)). |
| `--older-than DAYS` | Only entries not accessed for DAYS days (see [Access age](access-age.md)). |

All of these are **display filters**. They decide which rows are printed, and
never change the totals. `rudu /data --depth 1` gives the same top-level
numbers as a full listing.

## Extra columns

| Flag | Adds |
|------|------|
| `--show-owner` | The username owning each entry. |
| `--show-inodes` | For each directory, the number of entries directly inside it (files and subdirectories). |
| `--show-atime` | Last access date, age in days, and bytes at risk of a purge (see [Access age](access-age.md)). |

```console
$ rudu project --depth 1 --sort size --show-owner --show-inodes
[DIR]  3.42 MB      sam        4
[DIR]  3.37 MB      sam        3      data
[DIR]  20.48 kB     sam        1      src
[DIR]  12.29 kB     sam        1      config
[DIR]  8.19 kB      sam        1      docs
```

## Threads

rudu uses every core by default. On network and parallel filesystems (Lustre,
NFS, GPFS, BeeGFS, CephFS, PanFS, AFS, 9P, SMB) it uses at most 8 threads and
says so on stderr. On those filesystems each file lookup is a round trip to a
metadata server shared with other users, so more threads mainly add load.
`--threads N` overrides both defaults. See [Running on HPC systems](hpc.md).

## Timing a scan

`--profile` adds a breakdown of where the time went to the end of the output:
setup, cache load, directory walk, disk-usage I/O, aggregation, filtering,
output, and the peak memory use. It is printed to stdout, so leave it off when
you are piping CSV or JSON into another program.
