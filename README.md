# rudu

[![CI](https://github.com/greensh16/rudu/actions/workflows/ci.yml/badge.svg)](https://github.com/greensh16/rudu/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rudu-hpc)](https://crates.io/crates/rudu-hpc)
[![User guide](https://img.shields.io/badge/docs-user%20guide-blue)](https://greensh16.github.io/rudu/)
[![Release](https://img.shields.io/github/v/release/greensh16/rudu)](https://github.com/greensh16/rudu/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/greensh16/rudu/total)](https://github.com/greensh16/rudu/releases)
[![License](https://img.shields.io/github/license/greensh16/rudu)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey)](https://greensh16.github.io/rudu/installation.html)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange)](https://doc.rust-lang.org/edition-guide/rust-2024/index.html)
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.19160335.svg)](https://doi.org/10.5281/zenodo.19160335)

<div align="center">
  <img src="https://github.com/user-attachments/assets/721ab886-1d01-4572-9f9f-63dc77ef2698" width="200" height="200" />
</div>

**`rudu`** is a high-performance, Rust-powered replacement for the traditional Unix `du` command. It uses multithreading (`rayon`) for fast parallel directory traversal, reports true disk usage (`st_blocks × 512`), and adds filtering, CSV export, incremental caching, and memory limiting — all with Rust's memory-safety guarantees.

---

## Quick Start

```bash
rudu                                          # scan current directory
rudu /data --depth 2 --sort size              # top 2 levels, largest first
rudu /project --exclude .git --output out.csv # exclude .git, export to CSV
rudu /lustre --memory-limit 900 --no-cache    # HPC cluster with 1 GB job limit
rudu /scratch/ab12 --older-than 100 --sort size  # what a 100-day purge will take
rudu /project --min-size 10MB                 # hide anything under 10 MB
rudu /g/data/ab12 --modified-before 1y --depth 2  # trees untouched for a year
rudu /scratch/ab12 --preset hpc               # built-in preset: owners, access age, by size
rudu /data --format json | jq .summary        # structured output
rudu --report stocktake.html --source /g/data/gb02 /g/data/if69  # HTML stocktake
rudu rm /scratch/ab12/old_run                 # dry run: what would be deleted
rudu rm --yes /scratch/ab12/old_run           # parallel rm -rf
rudu rm --yes --older-than 90 /scratch/ab12   # delete only files unread for 90+ days
```

For every option, with examples, see the **[user guide](https://greensh16.github.io/rudu/)**, or `man rudu`.

---

## Features

- **Parallel scanning** — work-stealing thread pool via `rayon`; configurable with `--threads N`
- **True disk usage** — `st_blocks × 512`, same as `du`
- **Depth, size & exclusion filtering** — `--depth N`, `--min-size 10MB`, `--max-size 1GB`, `--exclude PATTERN`, opt-in `--auto-exclude`
- **Flexible output** — terminal table, CSV, or JSON (`--format`, see the [JSON schema](https://greensh16.github.io/rudu/reference/json-schema.html))
- **Owner & inode info** — `--show-owner`, `--show-inodes`; `--count-only` counts inodes per directory without a `stat` per file, for chasing inode quotas
- **Access-age reporting** — `--show-atime` shows how close data is to a scratch purge policy (NCI `/scratch`: 100 days); `--older-than`, `--purge-days`
- **Modification-time filters** — `--modified-before` / `--modified-since` take ages (`7d`, `2w`, `3m`, `1y`) or dates (`2025-01-01`); a directory counts as modified when anything beneath it was
- **Config file & presets** — persistent defaults and named presets in `~/.rudu.toml` (`rudu --init-config`), plus built-in `--preset hpc` / `--preset dev`
- **HTML stocktake report** — `--report FILE --source PATH...` scans several data sources (e.g. NCI projects) and writes one self-contained page: storage, inodes, and access age per owner and per source, with an interactive chart and sortable table
- **Parallel deletion** — `rudu rm PATH...` removes trees (or, with `--older-than`/`--modified-before`/`--min-size`/…, only matching files) across all cores; a dry run unless `--yes`, never follows symlinks, never leaves the filesystem
- **Incremental caching** — skips unchanged subtrees on repeat scans; `--no-cache`, `--cache-ttl`
- **Memory limiting** — `--memory-limit MB`, or `auto` to use 90 % of a Slurm/PBS job's cgroup limit; graceful degradation at 95 % of limit
- **Comparing scans** — `rudu diff OLD.json NEW.json` (or `--compare OLD.json`) shows what grew, shrank, appeared or vanished, by path and by owner
- **Duplicate files** — `rudu dupes PATH...` reads only files that share a size, and only their ends unless they still match; `--estimate` reads nothing
- **Space by file type** — `--types`, and in every stocktake report
- **Keeps partial results** — Ctrl+C or a batch system's walltime `SIGTERM` still writes what was scanned, flagged partial; unreadable entries are counted and reported, and transient network-filesystem errors are retried (`--retries`, `--retry-delay`)
- **Performance profiling** — `--profile` prints per-phase timing

---

## Documentation

The **[rudu user guide](https://greensh16.github.io/rudu/)** covers installation, every feature, HPC usage and troubleshooting. Its source is in [`docs/`](docs/src/SUMMARY.md).

| | |
|---|---|
| [Installation](https://greensh16.github.io/rudu/installation.html) | Static binaries for HPC systems, crates.io, source |
| [Quick start](https://greensh16.github.io/rudu/quick-start.html) | The commands you'll use most |
| [Access age and scratch purges](https://greensh16.github.io/rudu/guide/access-age.html) | What a purge will take, and how accurate that is |
| [Deleting data with `rudu rm`](https://greensh16.github.io/rudu/guide/rm.html) | Parallel deletion and its safety rails |
| [Running on HPC systems](https://greensh16.github.io/rudu/guide/hpc.html) | Threads on Lustre, memory limits, PBS and Slurm jobs |
| [CLI reference](https://greensh16.github.io/rudu/reference/cli.html) | Every flag, generated from `--help` |

Man pages (`rudu.1`, `rudu-rm.1`, `rudu-diff.1`, `rudu-dupes.1`) are attached to each release and live in [`man/`](man/). API docs for the library crate are on [docs.rs](https://docs.rs/rudu-hpc).

---

## Benchmarks

| Directory | Files | `du` | `rudu` | Speedup |
|-----------|-------|------|--------|---------|
| Small (1 K files) | ~1,000 | 0.010 s | 0.619 s | 0.02×* |
| Medium (`/usr/bin`) | ~1,400 | 0.017 s | 0.015 s | 1.13× |
| Large (project) | ~10,000 | 0.106 s | 0.052 s | 2.04× |

\* For very small directories, startup and threading overhead outweighs the benefit. Performance gains scale with directory size.

---

## Installation

Prebuilt binaries for Linux (static, so they run on older HPC systems such as Gadi) and macOS are attached to every [release](https://github.com/greensh16/rudu/releases/latest); see the [installation guide](https://greensh16.github.io/rudu/installation.html).

```bash
# From source
git clone https://github.com/greensh16/rudu.git
cd rudu
cargo build --release
cargo install --path .

# From crates.io — note the package name is `rudu-hpc`
cargo install rudu-hpc
```

> The crate is published as **`rudu-hpc`** because the name `rudu` on crates.io
> was already taken by an unrelated project. The installed command is still
> `rudu`. Do not run `cargo install rudu` — that installs the other tool.

---

## Contributing

Contributions are welcome. For major changes please open an issue first.

```bash
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
mdbook serve docs --open    # preview the user guide
```

After changing a flag or its help text, regenerate the man pages and CLI reference with `RUDU_UPDATE_DOCS=1 cargo test --test cli_docs`.

---

## License

GNU General Public License — see [LICENSE](LICENSE).

## Acknowledgments

Built with [Rust](https://www.rust-lang.org/) · parallel processing via [Rayon](https://github.com/rayon-rs/rayon) · CLI via [Clap](https://github.com/clap-rs/clap) · progress via [Indicatif](https://github.com/console-rs/indicatif) · memory monitoring via [sysinfo](https://github.com/GuillaumeGomez/sysinfo)
