# Configuration file and presets

*Since 1.8.0.*

Flags you use on every run can live in a config file, `~/.rudu.toml`, and
named groups of flags can be saved as presets.

```bash
rudu --init-config        # write a commented starter file to ~/.rudu.toml
```

```toml
[defaults]                       # applied to every scan
exclude = [".snapshot", ".git"]
show-owner = true
purge-days = 60

[presets.stale]                  # applied with --preset stale
modified-before = "1y"
sort = "size"
depth = 3
```

```bash
rudu /g/data/ab12                    # uses [defaults]
rudu /g/data/ab12 --preset stale     # [defaults], then the preset on top
rudu /g/data/ab12 --depth 1          # the command line beats both
rudu /g/data/ab12 --no-config        # ignore the file entirely
```

When the file contributes anything, rudu prints the flags it added on stderr,
for example `Config (~/.rudu.toml, preset stale): --modified-before=1y --sort=size --depth=3`.

## Keys

Keys are rudu's long flag names, written `show-owner` or `show_owner`. Values
are what the flag takes on the command line:

| Flag kind | Example |
|---|---|
| On/off switch | `show-owner = true` (`false` is the default, so it changes nothing) |
| One value | `depth = 2`, `sort = "size"`, `min-size = "10MB"` |
| Several values | `exclude = [".git", "node_modules"]` (a single string works too) |

Each value goes through the same checks as on the command line, and an
invalid one is reported with the file it came from before anything is
scanned. Unknown keys are errors too, so a typo is noticed.

`config`, `no-config`, `preset` and `init-config` cannot be set in the file.

## Precedence

From highest to lowest:

1. Flags on the command line
2. The `--preset`
3. `[defaults]`
4. rudu's built-in defaults

A flag on the command line **replaces** the config value for that key. For
`exclude` that means the lists are not merged: `--exclude tmp` scans with only
`tmp` excluded.

## Built-in presets

Two presets work without any config file:

| Preset | Flags |
|---|---|
| `hpc` | `--show-owner --show-atime --sort size` |
| `dev` | `--auto-exclude --sort size --depth 1` |

A preset of the same name in your file replaces the built-in one.

## Where the file is

1. `--config FILE`, if given (it must exist)
2. `$RUDU_CONFIG`, if set; set but empty means no config file
3. `~/.rudu.toml`

A missing default file is not an error. `--init-config` writes to the same
place and never overwrites an existing file.

## What it applies to

Scans and `--report` runs. Not `rudu rm`: a deletion's filters should be
visible on the command line that runs it.
