# rudu

**rudu** is a fast, parallel replacement for `du`, built for the large shared
filesystems found on HPC systems such as NCI's Gadi.

It reports the same numbers as `du` (true disk usage, `st_blocks × 512`), but
walks directories on many threads at once. It also answers the questions that
come up on shared scratch and project storage:

- **Where is the space going?** Sort by size, limit by depth, hide anything
  smaller than a threshold.
- **What will the scratch purge take?** Show each file's last access time and
  how much of every directory is past the purge window (100 days on Gadi's
  `/scratch`).
- **Who owns the data?** Produce one HTML stocktake page covering several
  projects, broken down by owner, size, inode count and access age.
- **Can I clean it up quickly?** `rudu rm` deletes large trees in parallel. It
  can also delete only the files older or larger than a threshold. It is a dry
  run unless you pass `--yes`.

```console
$ rudu /scratch/ab12/$USER --depth 1 --sort size
[DIR]  1.21 TB
[DIR]  880.42 GB               model_runs
[DIR]  301.10 GB               ensembles
[DIR]  28.77 GB                analysis
...
```

## Where to start

- New to rudu? Go to [Installation](installation.md), then the
  [Quick start](quick-start.md).
- Looking for a particular flag? See the [CLI reference](reference/cli.md),
  which is generated from rudu's own `--help`, or run `man rudu`.
- Running on a cluster? See [Running on HPC systems](guide/hpc.md).

## About the name

The crate on crates.io is called **`rudu-hpc`** because `rudu` was already taken
there by an unrelated project. The command you run is still `rudu`.

rudu is free software under the GNU GPL v3. The source is on
[GitHub](https://github.com/greensh16/rudu), and it can be cited via
[Zenodo](https://doi.org/10.5281/zenodo.19160335).
