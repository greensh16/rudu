# Contributing

Contributions are welcome. For anything large, please open an
[issue](https://github.com/greensh16/rudu/issues) first.

## Building and testing

```bash
git clone https://github.com/greensh16/rudu.git
cd rudu
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

CI runs all of these on Linux and macOS. It also lints for the static musl
targets used in releases.

## Documentation

This guide is an [mdBook](https://rust-lang.github.io/mdBook/) in `docs/`.
Every push to `main` rebuilds and publishes it to GitHub Pages.

```bash
cargo install mdbook
mdbook serve docs --open      # live preview at http://localhost:3000
```

These files are **generated** from the clap definitions in `src/cli.rs` and
must not be edited by hand:

- `man/rudu.1`, and one `man/rudu-SUBCOMMAND.1` per subcommand (`rm`, `diff`,
  `dupes`)
- `docs/src/reference/cli.md`

After changing a flag, its help text, or the version in `Cargo.toml`, run:

```bash
RUDU_UPDATE_DOCS=1 cargo test --test cli_docs
```

Commit the regenerated files with your change. `cargo test` fails if they are
out of date.

The hand-written `EXAMPLES` and `SEE ALSO` sections of the man pages are in
`tests/cli_docs.rs`.

## Benchmarks

```bash
cargo bench --bench profiling -- --quick
scripts/perf_check.py --head target/release/rudu   # what CI's perf job runs
```

Use `cargo build --release` for any timing you report.
