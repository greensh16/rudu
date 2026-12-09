# Running on HPC systems

rudu was written for shared parallel filesystems such as Lustre on NCI's Gadi.
This page covers the settings that matter there.

## Use the static binary

Login and compute nodes often run an older Linux than the one rudu was built
on. The `rudu-linux-x86_64` [release binary](../installation.md) is statically
linked, so it runs on Gadi (Rocky 8) and similar systems without
`GLIBC_... not found` errors.

## Threads on parallel filesystems

Every file rudu looks at costs a request to the filesystem's metadata server,
and other users share that server. When the directory you scan is on Lustre,
NFS, GPFS, BeeGFS, CephFS, PanFS, AFS, 9P or SMB, rudu therefore uses **at most
8 threads** and tells you so on stderr. More threads rarely help there and add
load for everyone.

- `--threads N` overrides this, in either direction.
- `rudu rm` uses 8 threads on these filesystems even on a one-core job,
  because deletes wait on the server, not the CPU (see
  [Deleting data](rm.md#threads)).
- On local disks rudu uses every core.

## Login node or batch job?

A scan of a few hundred thousand files is fine on a login node. For anything
bigger, such as a whole project, a group stocktake or a large `rudu rm`, use a
batch job. Login nodes have per-user CPU and memory limits, and long jobs there
may be killed.

## Memory limits

Batch jobs are killed when they exceed their memory request. `--memory-limit MB`
keeps rudu inside a budget:

- rudu checks its own memory use while scanning.
- At about 95% of the limit it stops using the cache and drops optional work.
- At 100% it stops early and prints what it has. The results are then a
  **lower bound**, and JSON output marks them `"partial": true`.
- Unless you also give `--threads`, it uses at most 2 threads.

Set the limit a little below the job's memory request, to leave room for
everything else in the job:

```bash
rudu /g/data/ab12 --memory-limit 3500 --threads 4 --output ab12.csv
```

Or let rudu work it out: **`--memory-limit auto`** reads the job's memory
limit from its cgroup and uses 90% of it. Slurm, and PBS with cgroups, enforce
`--mem` / `-l mem` that way, as do containers. rudu prints the limit it chose:

```text
--memory-limit auto: 7372 MB, 90% of the 8 GiB cgroup limit (/sys/fs/cgroup/.../memory.max)
```

When there is no cgroup limit, `auto` applies none and says so. And when a
job does have a limit but you gave no `--memory-limit`, rudu prints a one-line
note: going over it gets rudu killed with no output at all, which
`--memory-limit` turns into partial results.

Memory use grows with the number of entries scanned, not their size. To size a
job, run a smaller part of the tree with `--profile`, which reports peak memory,
and scale up from there.

## A stocktake as a PBS job

Gadi uses PBS Pro. Jobs must declare which `/g/data` and `/scratch` projects
they touch with `-l storage`:

```bash
#!/bin/bash
#PBS -P ab12
#PBS -q normal
#PBS -l ncpus=4
#PBS -l mem=8GB
#PBS -l walltime=04:00:00
#PBS -l storage=gdata/gb02+gdata/if69+scratch/ab12
#PBS -l wd

export RUDU_CACHE_DIR=/scratch/ab12/$USER/.cache

~/bin/rudu --report stocktake.html \
    --source /g/data/gb02 /g/data/if69 \
    --report-title "Group data stocktake" \
    --threads 4 --memory-limit 7000
```

Submit it with `qsub stocktake.pbs`, then copy `stocktake.html` to your own
machine and open it in a browser.

## The same on Slurm

```bash
#!/bin/bash
#SBATCH --cpus-per-task=4
#SBATCH --mem=8G
#SBATCH --time=04:00:00

rudu /project/ab12 --threads "$SLURM_CPUS_PER_TASK" --memory-limit auto \
    --format json --output ab12.json
```

## When a job runs out of walltime

When a batch job reaches its time limit, Slurm sends `SIGTERM` and only kills
the job some seconds later (`KillWait`, 30 s by default); PBS does the same.
rudu treats `SIGTERM` like Ctrl+C: it stops scanning, writes what it has found
so far to the table, `--output` file or `--report`, marks it partial, and exits
with status 143. A multi-source report covers the sources finished so far,
with the interrupted one flagged.

So a stocktake that underestimated its walltime still leaves numbers behind:
lower bounds, clearly labelled, rather than nothing. The cache is not saved
from an interrupted scan, so the next run starts afresh.

## Transient errors on network filesystems

Reading an entry, or listing a directory, on NFS or Lustre can fail
transiently: a soft-mounted NFS server times out (`ETIMEDOUT`), or a file
handle goes stale under a concurrent rename (`ESTALE`). rudu retries those, and
`EINTR`/`EAGAIN`, three times by default, after 50, 100 and 200 ms. Other
errors, including `EIO`, fail at once, so a run of genuinely unreadable files
costs no waiting.

- `--retries N` sets the number of retries (0 to 10; 0 turns them off).
- `--retry-delay MS` sets the first delay; each later one doubles.

Both can go in [`~/.rudu.toml`](configuration.md) (`retries = 5`). A
directory listing that is retried resumes where the failed attempt stopped, so
nothing is counted twice.

Entries that still can't be read are counted and reported (see
[Partial results](output-formats.md#partial-results)); JSON output also counts
the retries in `summary.errors.lstat_retries` and
`summary.errors.read_dir_retries`.

## Inode quotas

Many sites limit the number of files as well as their size; NCI's `/g/data`
and `/scratch` do. To find where the inodes are, use
[`--count-only`](inodes.md): it counts from directory listings alone, with no
`stat` per file, which on Lustre is several times faster than a full scan.

## The `hpc` preset

`--preset hpc` turns on `--show-owner --show-atime --sort size`. Put your own
site's settings, such as `purge-days` or `exclude = [".snapshot"]`, in
[`~/.rudu.toml`](configuration.md) instead of typing them every time.

## Keeping the cache off your home quota

The cache goes under `~/.cache` by default. If home space is tight, set
`RUDU_CACHE_DIR` to scratch, as in the job above. See [Caching](caching.md).
