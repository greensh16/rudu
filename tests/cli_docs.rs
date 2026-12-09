//! Keeps the generated CLI documentation in step with `src/cli.rs`.
//!
//! The man pages in `man/` and the CLI reference page of the user guide
//! (`docs/src/reference/cli.md`) are generated from the clap definitions, so a
//! flag's help text has exactly one source. This test regenerates them and
//! fails if the committed copies differ, so a changed flag cannot ship with
//! stale docs.
//!
//! To regenerate after changing a flag, its help text, or the version:
//!
//! ```bash
//! RUDU_UPDATE_DOCS=1 cargo test --test cli_docs
//! ```

use clap::CommandFactory;
use rudu::cli::Args;
use std::fs;
use std::path::{Path, PathBuf};

const UPDATE_VAR: &str = "RUDU_UPDATE_DOCS";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// Hand-written roff appended to the generated pages. clap has no notion of an
// EXAMPLES or SEE ALSO section, and a man page without examples is half a page.
const SCAN_EXAMPLES: &str = r#".SH EXAMPLES
.TP
\fBrudu /data \-\-depth 2 \-\-sort size\fR
Top two levels of /data, largest first.
.TP
\fBrudu /project \-\-exclude .git node_modules \-\-output usage.csv\fR
Skip .git and node_modules, and write CSV instead of a table.
.TP
\fBrudu /scratch/ab12 \-\-older\-than 100 \-\-sort size\fR
What a 100\-day scratch purge would remove.
.TP
\fBrudu /g/data/ab12 \-\-modified\-before 1y \-\-depth 2 \-\-sort size\fR
Directories in which nothing has changed for a year, largest first.
.TP
\fBrudu /data \-\-format json | jq .summary\fR
Structured output for scripts.
.TP
\fBrudu /scratch/ab12 \-\-preset hpc\fR
Owners, access ages, largest first: the built\-in \fBhpc\fR preset.
.TP
\fBrudu \-\-report stocktake.html \-\-source /g/data/gb02 /g/data/if69\fR
One HTML page summarising several projects by owner, size, inodes and access age.
.TP
\fBrudu /lustre/big \-\-memory\-limit 900 \-\-no\-cache\fR
Stay inside a 1 GB batch job memory limit.
.TP
\fBrudu /scratch/ab12 \-\-memory\-limit auto\fR
Inside a Slurm or PBS job: stay under 90% of the job's cgroup memory limit.
.TP
\fBrudu /g/data/ab12 \-\-count\-only \-\-depth 2 \-\-sort size\fR
Which directories use the most inodes, without a stat per file.
.TP
\fBrudu /g/data/ab12 \-\-depth 2 \-\-compare last\-week.json\fR
What grew, shrank, appeared or vanished since an earlier JSON scan.
.TP
\fBrudu /g/data/ab12 \-\-types\fR
Space by file type (extension), after the listing.
.SH ENVIRONMENT
.TP
\fBRUDU_CACHE_DIR\fR
Directory whose rudu/ subdirectory holds the scan caches. Defaults to $XDG_CACHE_HOME, then ~/.cache.
.TP
\fBRUDU_CONFIG\fR
Config file to read instead of ~/.rudu.toml. Set but empty: read no config file.
.SH FILES
.TP
\fI~/.rudu.toml\fR
Default flags in a \fB[defaults]\fR table, and named presets in \fB[presets.NAME]\fR tables, keyed by long flag name. Flags on the command line take precedence. \fBrudu \-\-init\-config\fR writes a commented starter file.
.SH EXIT STATUS
0 on success, including a scan cut short by \fB\-\-memory\-limit\fR. 130 or 143 when interrupted by SIGINT (Ctrl+C) or SIGTERM: the partial results found so far are written first. 1 on any other error.
"#;

const RM_EXAMPLES: &str = r#".SH EXAMPLES
.TP
\fBrudu rm /scratch/ab12/old_run\fR
Dry run: report what would be deleted, and delete nothing.
.TP
\fBrudu rm \-\-yes /scratch/ab12/old_run\fR
Delete the tree in parallel, like rm \-rf.
.TP
\fBrudu rm \-\-yes \-\-older\-than 90 \-\-remove\-empty\-dirs /scratch/ab12\fR
Delete only files not accessed for 90 days or more, then any directories left empty.
.TP
\fBrudu rm \-\-list \-\-modified\-before 2y /scratch/ab12/runs\fR
Dry run: list files not modified for two years.
"#;

const DIFF_EXAMPLES: &str = r#".SH EXAMPLES
.TP
\fBrudu /g/data/ab12 \-\-depth 3 \-\-format json \-\-output $(date +%F).json\fR
Save a scan to compare later (from cron or a weekly batch job).
.TP
\fBrudu diff 2026\-12\-01.json 2026\-12\-08.json\fR
The 50 largest changes between the two scans, and by owner when both list owners.
.TP
\fBrudu diff old.json new.json \-\-min\-change 10GB \-\-depth 1 \-\-limit 0\fR
Every top\-level directory that changed by 10 GB or more.
"#;

const DUPES_EXAMPLES: &str = r#".SH EXAMPLES
.TP
\fBrudu dupes \-\-estimate /g/data/ab12\fR
How much would have to be read, without reading anything.
.TP
\fBrudu dupes \-\-min\-size 100MB /g/data/ab12 /scratch/ab12\fR
Large files duplicated within or across two trees.
.TP
\fBrudu dupes /project \-\-format csv \-\-output dupes.csv \-\-limit 0\fR
Every duplicate set as CSV, one row per file.
"#;

const SEE_ALSO: &str = r#".SH SEE ALSO
\fBdu\fR(1), \fBrm\fR(1)
.PP
Full user guide: https://greensh16.github.io/rudu/
"#;

/// The man pages: `rudu.1`, plus one page per subcommand (`rudu-rm.1`,
/// `rudu-diff.1`, `rudu-dupes.1`).
fn man_pages() -> Vec<(PathBuf, String)> {
    let mut cmd = Args::command();
    // Resolve bin names so the subcommand page shows `rudu rm`, not `rm`.
    cmd.build();

    let mut pages = Vec::new();
    let render = |cmd: clap::Command, extra: &str| {
        let mut buf = Vec::new();
        clap_mangen::Man::new(cmd)
            .render(&mut buf)
            .expect("rendering a man page into memory cannot fail");
        let mut page = String::from_utf8(buf).expect("man page is UTF-8");
        page.push_str(extra);
        page.push_str(SEE_ALSO);
        page
    };

    for sub in cmd.get_subcommands() {
        if sub.get_name() == "help" {
            continue;
        }
        let name = format!("rudu-{}", sub.get_name());
        let extra = match sub.get_name() {
            "rm" => RM_EXAMPLES,
            "diff" => DIFF_EXAMPLES,
            "dupes" => DUPES_EXAMPLES,
            _ => "",
        };
        pages.push((
            repo_root().join("man").join(format!("{name}.1")),
            // Subcommands carry no version of their own; give the page rudu's.
            render(
                sub.clone()
                    // `Command::name` needs a 'static str; leaking a few bytes
                    // in a test is harmless.
                    .name(&*Box::leak(name.into_boxed_str()))
                    .version(env!("CARGO_PKG_VERSION")),
                extra,
            ),
        ));
    }
    pages.insert(
        0,
        (repo_root().join("man/rudu.1"), render(cmd, SCAN_EXAMPLES)),
    );
    pages
}

/// The "CLI reference" page of the mdBook user guide.
fn cli_reference() -> (PathBuf, String) {
    let body = clap_markdown::help_markdown_custom::<Args>(
        &clap_markdown::MarkdownOptions::new()
            .title("CLI reference".to_string())
            .show_footer(false)
            .show_table_of_contents(true),
    );
    let page = format!(
        "<!-- Generated from src/cli.rs by tests/cli_docs.rs. Do not edit by hand:\n     \
         run `RUDU_UPDATE_DOCS=1 cargo test --test cli_docs` instead. -->\n\n{body}"
    );
    (repo_root().join("docs/src/reference/cli.md"), page)
}

fn check(path: &Path, expected: &str, stale: &mut Vec<String>) {
    let rel = path.strip_prefix(repo_root()).unwrap_or(path).display();
    if std::env::var_os(UPDATE_VAR).is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, expected).unwrap();
        eprintln!("updated {rel}");
        return;
    }
    match fs::read_to_string(path) {
        Ok(actual) if actual == expected => {}
        Ok(_) => stale.push(format!("{rel} is out of date")),
        Err(_) => stale.push(format!("{rel} is missing")),
    }
}

#[test]
fn generated_cli_docs_are_up_to_date() {
    let mut stale = Vec::new();
    for (path, text) in man_pages() {
        check(&path, &text, &mut stale);
    }
    let (path, text) = cli_reference();
    check(&path, &text, &mut stale);

    assert!(
        stale.is_empty(),
        "{}\n\nThe CLI docs are generated from src/cli.rs. Regenerate them with:\n\n    \
         {UPDATE_VAR}=1 cargo test --test cli_docs\n",
        stale.join("\n")
    );
}
