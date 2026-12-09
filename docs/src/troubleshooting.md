# Troubleshooting and FAQ

## Installing

**`cargo install rudu` installed something else.**
On crates.io, rudu is published as `rudu-hpc`. Run `cargo uninstall rudu`,
then `cargo install rudu-hpc`.

**`version 'GLIBC_2.34' not found` (or similar) on a cluster.**
You have a glibc-linked build, probably the `-gnu` release asset or one you
compiled on a newer machine. Use the static `rudu-linux-x86_64` binary from the
[releases page](https://github.com/greensh16/rudu/releases/latest).

**macOS says the binary "cannot be opened".**
Run `xattr -d com.apple.quarantine rudu` on the downloaded file.

## The numbers

**rudu's sizes don't match `du -h`.**
rudu prints decimal units (1 kB = 1000 bytes), and `du -h` uses 1024. Compare
exact byte counts instead: `du -B1 -s PATH` against the `size_bytes` column in
CSV or JSON output. These should match.

**They don't match `ls -l` either.**
`ls -l` shows apparent size, meaning a file's length. rudu and `du` show disk
usage, meaning the blocks actually allocated. Small files take at least one
block, and sparse or compressed files can take less than their length.

**A file I just changed still shows its old size.**
That is the cache. Editing a file in place doesn't change its directory, so a
cached run can't see it. Run with `--no-cache`. See [Caching](guide/caching.md).

**`--show-inodes` shows 0 for every directory.**
This is a known issue, still present in 1.8.0. If the cache was written by a run *without*
`--show-inodes`, a later cached run shows 0. Add `--no-cache` to get the right
counts.

**A directory's LAST ACCESS shows `-`.**
The directory has no files beneath it, so there's no file access time to
report. A directory's own access time isn't used, because the scan itself
updates it.

**My data shows as older than it is.**
Cached access times can lag behind real ones. rudu always errs towards "older".
Use `--no-cache` for exact values. See
[Access age](guide/access-age.md#how-accurate-is-it).

## Flags

**rudu scanned the current directory instead of the one I gave.**
The path probably came after `--exclude`, which takes every following word as
a pattern. Put the path first: `rudu /data --exclude .git`. See
[Excluding](guide/excluding.md).

**`--exclude src/temp` doesn't exclude anything.**
Patterns that contain `/` are matched against the whole path, including the
directory you scanned. Write `--exclude '**/src/temp'`.

**`rudu rm` says it removed nothing.**
That is intended: without `--yes` it is a dry run. See
[Deleting data](guide/rm.md).

**How do I get rid of the banner and emoji?**
They're all printed to stderr, so `2>/dev/null` hides them. The table, CSV and
JSON go to stdout.

## Still stuck?

Open an issue on [GitHub](https://github.com/greensh16/rudu/issues). Include
`rudu --version`, the exact command and the filesystem type (`df -T PATH` on
Linux).
