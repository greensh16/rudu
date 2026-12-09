# Man pages

rudu has two man pages:

- `rudu(1)` covers scanning, output and reports.
- `rudu-rm(1)` covers deletion.

They are generated from the same source as `rudu --help` and the
[CLI reference](cli.md), so all three always agree.

## Installing

The pages are attached to each [GitHub
release](https://github.com/greensh16/rudu/releases/latest) as `rudu.1` and
`rudu-rm.1`. They are also in the `man/` directory of the source tree.

```bash
mkdir -p ~/.local/share/man/man1
cp rudu.1 rudu-rm.1 ~/.local/share/man/man1/
man rudu
```

If `man rudu` can't find the page, add the directory to your `MANPATH` in
`~/.bashrc`:

```bash
export MANPATH="$HOME/.local/share/man:$MANPATH"
```

The trailing `:` matters. It keeps the system's default man path as well.

To read a page without installing it, run `man ./rudu.1` (on Linux, use
`man -l rudu.1`).
