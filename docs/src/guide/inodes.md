# Counting inodes

*Since 1.9.1.*

Many sites limit the number of files a project may have, not just their size;
NCI enforces inode quotas on `/g/data` and `/scratch`. To find where the
inodes are, use `--count-only`:

```console
$ rudu /g/data/ab12 --count-only --depth 1 --sort size
             INODES  PATH
[DIR]     4,210,377
[DIR]     3,902,118  envs
[DIR]       251,004  runs
[DIR]        57,255  src
```

Each directory's count is the directory itself plus everything beneath it, as
`du --inodes` reports. `--sort size` sorts by count.

## Why it is faster

A normal scan reads every entry's metadata with `lstat`, to get its size. On
Lustre that asks the storage servers holding each file for its size, a round
trip per file. `--count-only` reads only directory listings, which say whether
each entry is a directory, and never `stat`s a file. On a local disk it is
several times faster than a full scan; on Lustre the gap is usually wider.

## What you give up

- **No sizes, owners or times.** Flags that need them (`--show-owner`,
  `--show-atime`, `--min-size`, `--modified-before`, …) are refused.
- **Directories only.** Files are counted, not listed.
- **Hard links count once per link**, as `du --inodes -l` does. Telling links
  apart needs the `stat` this mode avoids. Quota tools count an inode once, so
  a tree full of hard links shows more here than the quota does.
- **No cache.** The cache is keyed on metadata this mode never reads.

`--show-inodes` on a normal scan is different: it counts a directory's
*direct* children only, and costs nothing extra.

JSON output carries the total in `summary.total_inodes`, with the size fields
`null`. Two `--count-only` scans can be [compared](comparing-scans.md).
