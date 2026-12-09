# Excluding files and directories

`--exclude` skips entries during the walk. Unlike the display filters, excluded
data is **not counted**: rudu never reads it, so totals go down and the scan is
faster.

```bash
rudu . --exclude .git node_modules target
rudu . --exclude '*.log' '*.tmp'
rudu /data --exclude scratch_copy --exclude '*.bak'   # repeating the flag works too
```

> **Put `PATH` before `--exclude`.** `--exclude` takes every word after it
> as a pattern, up to the next flag. `rudu --exclude .git /data` therefore
> treats `/data` as a second pattern and scans the current directory. Write
> `rudu /data --exclude .git`, or use the `--exclude=.git` form, which takes
> exactly one pattern.

## How patterns match

Patterns are [glob patterns](https://docs.rs/globset/latest/globset/#syntax).
How a pattern is used depends on whether it contains a `/`.

**A pattern without `/` matches a name at any depth.** rudu rewrites
`PATTERN` into `**/PATTERN` and `**/PATTERN/**`. The first form matches the
entry itself and the second matches everything inside it.

| Pattern | Skips |
|---------|-------|
| `node_modules` | every directory (or file) called `node_modules`, and everything inside it |
| `'*.log'` | every file ending in `.log`, anywhere |
| `'run_0[0-4]*'` | entries whose names start with `run_00` to `run_04` |
| `temp/` | the same as `temp`. A trailing `/` is ignored. |

**A pattern with `/` is matched against the whole path, as rudu sees it.** The
path rudu sees starts with the `PATH` you typed, so `rudu project --exclude
src/temp` does **not** skip `project/src/temp`. Start such patterns with `**/`:

```bash
rudu project --exclude '**/src/temp'      # skips project/src/temp
rudu /g/data/ab12 --exclude '**/raw/2019*' # skips raw/2019... wherever it is
```

**Quote patterns that contain `*`, `?` or `[`.** If you don't, the shell may
expand them against the current directory before rudu sees them.

## `--auto-exclude`

`--auto-exclude` adds a list of common noise directories in one flag: `.git`,
`.hg`, `.svn`, `node_modules`, `target`, `__pycache__`, `.pytest_cache`,
`.mypy_cache`, `.ruff_cache` and `.tox`. The list is printed to stderr when it
is applied.

It is off by default for two reasons. Excluded data isn't counted, so totals
stop matching `du`. And on shared storage, a directory called `target` or
`build` might be real data.

## Excluding versus hiding

| You want | Use |
|----------|-----|
| Don't count it, and don't spend time reading it | `--exclude` |
| Count it, but don't list it | `--depth`, `--min-size`, `--max-size`, `--show-files false` |

## With `rudu rm`

`rudu rm --exclude` uses the same pattern rules. It **protects** matching
entries and everything beneath them from deletion. See
[Deleting data](rm.md).

## Tips

- Shell aliases are handy for exclusion sets you use often. Use the `=` form
  so that the path you add afterwards isn't taken as a pattern:
  ```bash
  alias rudu-code='rudu --exclude=.git --exclude=node_modules --exclude=.venv'
  rudu-code ~/projects --depth 1
  ```
- To check that a pattern works, compare the totals with and without it at
  `--depth 1`.
