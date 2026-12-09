# Quick start

Run `rudu` with a directory and it lists everything beneath it with its disk
usage, like `du -a`:

```console
$ rudu project
[DIR]  3.42 MB
[DIR]  12.29 kB                config
[FILE] 8.19 kB                 config/settings.toml
[DIR]  3.37 MB                 data
[DIR]  45.06 kB                data/cache
[FILE] 40.96 kB                data/cache/cache.dat
...
```

The first row is the directory you asked about. Paths are shown relative to it.
A banner, the thread count and cache statistics are printed to stderr, so they
never end up in a pipe or a file.

With no path, rudu scans the current directory.

## The commands you'll use most

```bash
rudu /data --depth 1 --sort size        # biggest top-level directories first
rudu /data --depth 2 --show-files false # directories only, two levels down
rudu /project --min-size 1GB --sort size  # only things of 1 GB or more
rudu /project --exclude .git node_modules # skip these names everywhere
rudu /data --show-owner --show-inodes   # who owns it, how many entries
```

## Scratch purges

On a filesystem that deletes files nobody has read for N days, such as Gadi's
`/scratch` with its 100-day policy:

```bash
rudu /scratch/ab12/$USER --show-atime --depth 1        # how close to the purge?
rudu /scratch/ab12/$USER --older-than 100 --sort size  # what the purge will take
```

See [Access age and scratch purges](guide/access-age.md).

## Saving the results

```bash
rudu /data --output usage.csv               # CSV file
rudu /data --format json | jq .summary      # JSON on stdout
rudu --report stocktake.html --source /g/data/ab12 /g/data/cd34  # HTML report
```

See [CSV and JSON output](guide/output-formats.md) and
[Stocktake reports](guide/reports.md).

## Deleting

```bash
rudu rm /scratch/ab12/old_run          # dry run: shows what would go
rudu rm --yes /scratch/ab12/old_run    # parallel rm -rf
```

See [Deleting data with rudu rm](guide/rm.md) before you use `--yes`.

## Getting help

- `rudu --help` gives a summary of every flag. `rudu -h` is shorter, and
  `rudu rm --help` covers deletion.
- `man rudu` and `man rudu-rm`, if the [man pages](reference/man.md) are
  installed.
- The [CLI reference](reference/cli.md) has the same content as `--help`, all
  on one page.
