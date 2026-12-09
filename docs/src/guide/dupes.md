# Finding duplicate files

*Since 1.9.0.*

`rudu dupes` finds files with identical contents under different names, in
one tree or across several:

```console
$ rudu dupes /g/data/ab12 /scratch/ab12
3 copies × 12.40 GB = 24.80 GB reclaimable
  /g/data/ab12/inputs/era5_2020.nc
  /scratch/ab12/run1/era5_2020.nc
  /scratch/ab12/run2/era5_2020.nc

2 copies × 3.10 GB = 3.10 GB reclaimable
  ...

18240 files, 412 candidates, 41.93 GB read: 37 duplicate sets, 31.02 GB reclaimable.
```

It only reports. Deciding which copy to keep is yours; [`rudu rm`](rm.md)
can then delete the others.

## It reads file contents, as little as it can

Every other rudu command reads only metadata. Finding duplicates means reading
data, so `dupes` is a separate command and keeps reads to a minimum:

1. A metadata walk groups files by size. A file whose size no other file
   shares can't have a duplicate and is never opened.
2. Files that share a size are compared on their first and last 4 KiB. Most
   lookalikes differ there.
3. Only files that still match are read in full and hashed (XXH3-128). Equal
   size and equal hash are reported as duplicates.

To see the cost first, `--estimate` stops after step 1 and reports the most
that would be read, without opening anything:

```console
$ rudu dupes --estimate /g/data/ab12
18240 files, 412 candidates: at most 93.10 GB would be read (usually far less: most differ in their first or last 4 KiB).
```

On a parallel filesystem, reading data goes to the storage servers, so
`dupes` uses 4 threads there by default (up to 8 on local disks). `--threads N`
overrides that. Run big searches as a batch job.

## Details

- **Hard links are one file**, not duplicates: they share the storage
  already. Empty files are ignored, and `--min-size SIZE` ignores more
  (`--min-size 100MB` finds the copies worth deleting, and reads far less).
- **Access times are preserved** on Linux where the kernel allows it (files
  you own): files are opened with `O_NOATIME`, so checking a scratch tree does
  not make old data look recently used to a purge policy or to
  [`--show-atime`](access-age.md). Files owned by others are read normally.
- Symlinks are never followed, and the search stays on the filesystem of each
  PATH.
- Sizes are file lengths, so `reclaimable` can differ slightly from disk usage.
- Files that can't be read are left out and counted in a warning.

| Flag | Effect |
|------|--------|
| `--min-size SIZE` | Ignore smaller files (default 1 byte). |
| `--exclude PATTERN` | Skip matching names and everything beneath them. |
| `--estimate` | Report what would be read; read nothing. |
| `--limit N` | Show the N sets that reclaim most (default 50; `0` shows all). |
| `--format table\|csv\|json`, `--output FILE` | CSV has one row per file, with a `set` number. |
| `--threads N` | Threads reading files. |
