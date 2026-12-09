# Caching

rudu remembers what it found, so a repeat scan of a mostly unchanged tree is
much faster. Caching is on by default.

```console
$ rudu /g/data/ab12 --depth 1
📦 No cache found, performing full scan
...
$ rudu /g/data/ab12 --depth 1
📊 Cache stats: 412 hits, 3 misses (99% hit rate)
...
```

## How it decides what to reuse

After each scan, rudu records every directory's modification time and link
count, plus every entry's size, owner and access time. On the next scan of the
same root, a directory is reused only if it, **and every directory beneath
it**, still has the same modification time and link count. Creating, deleting
or renaming anything at any depth changes a directory's modification time, so
those changes are always picked up.

The top-level directory you scan is always re-read.

## What the cache can miss

**Editing a file in place** (appending to a log, overwriting a NetCDF file)
changes the file but not its directory, so a cached run can show the old size.
That is the one thing the cache can't detect. It catches up when:

- the cache expires (`--cache-ttl`, default 7 days), or
- you run with `--no-cache`.

Use `--no-cache` when you need exact numbers right now, for example before and
after a cleanup.

**Access times** in the cache can be older than the real ones, because reading
a file doesn't change its directory. rudu errs on the side of over-stating age
(see [Access age](access-age.md#how-accurate-is-it)). `rudu rm` never uses
the cache.

## Options

| Flag | Effect |
|------|--------|
| `--no-cache` | Ignore the cache and don't write one. Every entry is read fresh. |
| `--cache-ttl SECONDS` | Throw the cache away once it is older than this. The default is 604800 (7 days). |

The whole cache for a root is also discarded when rudu is upgraded, or when
the top-level directory itself changes.

## Where it's stored

One file per scanned directory, in:

1. `$RUDU_CACHE_DIR/rudu/` if `RUDU_CACHE_DIR` is set,
2. otherwise `$XDG_CACHE_HOME/rudu/`,
3. otherwise `~/.cache/rudu/`.

The cache is never written inside the tree being scanned. On HPC systems with
a small home quota, you can point `RUDU_CACHE_DIR` somewhere roomier:

```bash
export RUDU_CACHE_DIR=/scratch/ab12/$USER/.cache
```

It is always safe to delete the cache directory.

## Memory limits

When a scan with `--memory-limit` gets close to its limit, rudu stops using the
cache to save memory. If the limit cuts the scan short, nothing is saved. See
[Running on HPC systems](hpc.md#memory-limits).
