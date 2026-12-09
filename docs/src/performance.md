# Performance

## What makes rudu fast

- **Parallel metadata reads.** Listing directories is sequential, but reading
  every entry's size, owner and timestamps (one `lstat` each) runs across all
  threads. On large trees, those reads are where the time goes.
- **One system call per entry.** Size, owner, access time and hard-link
  identity all come from the same `lstat`. Turning on `--show-owner` or
  `--show-atime` adds no extra file system calls. Owner names are looked up
  once per user, not once per file.
- **Incremental scans.** Unchanged subtrees come from the [cache](guide/caching.md)
  instead of the filesystem.

## Benchmarks

Local SSD, macOS, cold cache:

| Directory | Files | `du` | `rudu` | Speedup |
|-----------|-------|------|--------|---------|
| Small | ~1,000 | 0.010 s | 0.619 s | 0.02× |
| Medium (`/usr/bin`) | ~1,400 | 0.017 s | 0.015 s | 1.13× |
| Large (project) | ~10,000 | 0.106 s | 0.052 s | 2.04× |

For very small directories, starting the thread pool costs more than it saves.
The gain grows with the size of the tree and the latency of the filesystem.

Deleting 100,000 files on Gadi `/scratch` (Lustre) with one CPU: `rm -rf` took
20.2 s and `rudu rm` with 8 threads took 4.6 s. See
[Deleting data](guide/rm.md#threads).

## Tuning

| Situation | Suggestion |
|-----------|------------|
| Local disk, big tree | Leave the defaults. rudu uses every core. |
| Lustre, NFS, GPFS and similar | The default of at most 8 threads is a good balance. Try `--threads 4` to `16` if you own the job and nobody else shares the server. |
| Repeated scans of the same tree | Keep the cache on. Lower `--cache-ttl` if files are edited in place often. |
| A one-off scan | `--no-cache` saves writing a cache you won't use. |
| Lots of known noise | `--exclude` skips those trees entirely (see [Excluding](guide/excluding.md)). |
| Memory-limited batch job | `--memory-limit` with an explicit `--threads` (see [HPC](guide/hpc.md#memory-limits)). |

`--profile` shows where a run spends its time and its peak memory. That is the
quickest way to tell whether a slow scan is waiting on the filesystem or on
rudu.

## Reproducing the numbers

The repository has [Criterion](https://github.com/bheisler/criterion.rs)
benchmarks (`cargo bench`) and the script CI uses to catch regressions
(`scripts/perf_check.py`). See [Contributing](contributing.md).
