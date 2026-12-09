# Installation

rudu runs on Linux (x86_64 and aarch64) and macOS (Apple Silicon). There are
three ways to install it.

## Prebuilt binary (recommended on HPC systems)

Each [GitHub release](https://github.com/greensh16/rudu/releases/latest) has a
single-file binary for each platform:

| File | For |
|------|-----|
| `rudu-linux-x86_64` | Linux on x86_64, including older systems such as Gadi (Rocky 8). Statically linked, so it does not depend on the system's glibc. |
| `rudu-linux-aarch64` | Linux on ARM64. Also static. |
| `rudu-linux-x86_64-gnu` | Modern x86_64 Linux distributions. Linked against glibc 2.35 or newer, and slightly faster under heavy threading. |
| `rudu-macos-arm64` | macOS on Apple Silicon. |

Each file has a `.sha256` checksum next to it. To install into `~/bin` on a
Linux login node:

```bash
cd ~/bin    # or any directory on your PATH
curl -LO https://github.com/greensh16/rudu/releases/latest/download/rudu-linux-x86_64
curl -LO https://github.com/greensh16/rudu/releases/latest/download/rudu-linux-x86_64.sha256
sha256sum -c rudu-linux-x86_64.sha256
mv rudu-linux-x86_64 rudu
chmod +x rudu
rudu --version
```

If `~/bin` is not on your `PATH` yet, add `export PATH="$HOME/bin:$PATH"` to
your `~/.bashrc`.

On macOS, use `shasum -a 256 -c` instead of `sha256sum -c`. If macOS blocks a
downloaded binary, run `xattr -d com.apple.quarantine rudu`.

### Man pages

Releases also include the man pages `rudu.1`, `rudu-rm.1`, `rudu-diff.1` and
`rudu-dupes.1`. Put them in a
`man1` directory on your `MANPATH`:

```bash
mkdir -p ~/.local/share/man/man1
cd ~/.local/share/man/man1
for page in rudu rudu-rm rudu-diff rudu-dupes; do
  curl -LO "https://github.com/greensh16/rudu/releases/latest/download/$page.1"
done
man rudu
```

Many systems already search `~/.local/share/man`. If `man rudu` says
there is no entry, add `export MANPATH="$HOME/.local/share/man:$MANPATH"` to
your shell profile. See [Man pages](reference/man.md) for details.

## From crates.io

If you have a Rust toolchain (Rust 1.88 or newer):

```bash
cargo install rudu-hpc
```

The package is called **`rudu-hpc`**, and the command it installs is `rudu`.
Don't run `cargo install rudu`: that installs an unrelated project.

To upgrade, run the same command again. To remove it, run
`cargo uninstall rudu-hpc`.

## From source

```bash
git clone https://github.com/greensh16/rudu.git
cd rudu
cargo install --path .
```

To build a static Linux binary like the release ones, run
`rustup target add x86_64-unknown-linux-musl`, then
`cargo build --release --target x86_64-unknown-linux-musl`. No musl toolchain
is needed, because the repository configures `rust-lld` as the linker.

## Checking it works

```console
$ rudu --version
rudu 1.9.0
$ rudu --help
```

Next, go to the [Quick start](quick-start.md).
