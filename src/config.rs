//! The configuration file, `~/.rudu.toml`: persistent defaults and named
//! presets.
//!
//! ```toml
//! [defaults]            # applied to every scan
//! exclude = [".snapshot"]
//! show-owner = true
//!
//! [presets.big]         # applied with --preset big
//! sort = "size"
//! depth = 2
//! ```
//!
//! Keys are the long flag names, with or without dashes (`show-owner` or
//! `show_owner`). Precedence, highest first: flags on the command line, the
//! `--preset`, `[defaults]`, then rudu's built-in defaults. A flag given on the
//! command line replaces the config value of the same key entirely — for
//! `exclude` too, which is not merged.
//!
//! The file is found at `--config FILE`, else `$RUDU_CONFIG` (set but empty
//! means "no config file"), else `~/.rudu.toml`; `--no-config` skips it. A
//! missing default file is not an error. The `hpc` and `dev` presets are built
//! in (see [`BUILTIN_PRESETS`]); a preset of the same name in the file replaces
//! the built-in one.
//!
//! Config only applies to scans and reports, never to `rudu rm`: a deletion's
//! filters should be visible on the command line that runs it.
//!
//! # How values are applied
//!
//! Each config value is turned back into the command-line flag it stands for
//! (`depth = 2` becomes `--depth=2`), and the command line is parsed once more
//! with those flags added — but only for flags the user did not type. So every
//! value goes through exactly the same parser, validation and conflict checks
//! as on the command line, and an error names the file it came from.

use crate::cli::Args;
use anyhow::{Context, Result, bail};
use clap::parser::ValueSource;
use clap::{ArgAction, CommandFactory, FromArgMatches};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Environment variable naming the config file; set but empty disables it.
pub const ENV_VAR: &str = "RUDU_CONFIG";

/// File name of the default config file, in the home directory.
pub const FILE_NAME: &str = ".rudu.toml";

/// Presets available without any config file.
pub const BUILTIN_PRESETS: &str = r#"
# Shared HPC storage: who owns what, and how close it is to a purge.
[presets.hpc]
show-owner = true
show-atime = true
sort = "size"

# A source tree: skip VCS and build noise, top level only, largest first.
[presets.dev]
auto-exclude = true
sort = "size"
depth = 1
"#;

/// Flags that select or manage the config itself, so cannot be set in it.
const NOT_CONFIGURABLE: &[&str] = &[
    "config",
    "no-config",
    "preset",
    "init-config",
    "help",
    "version",
];

/// The starter file written by `--init-config`.
pub const STARTER: &str = r#"# rudu configuration file.
#
# Keys are rudu's long flag names (`show-owner` or `show_owner`). Flags typed
# on the command line always win over this file; --no-config ignores it.
# See `rudu --help` for every flag.

[defaults]
# Applied to every scan. Uncomment to use.
# exclude = [".snapshot", ".git"]   # patterns, as for --exclude
# show-owner = true
# sort = "size"                     # or "name"
# purge-days = 100                  # access-age threshold (NCI /scratch: 100)
# cache-ttl = 604800                # seconds
# threads = 8

# Named presets, applied with --preset NAME on top of [defaults].
# `hpc` and `dev` are built in; defining them here replaces the built-in ones:
#
#   hpc: show-owner = true, show-atime = true, sort = "size"
#   dev: auto-exclude = true, sort = "size", depth = 1

# [presets.stale]
# modified-before = "1y"
# show-owner = true
# sort = "size"
# depth = 3
"#;

/// The result of parsing the command line with the config applied.
#[derive(Debug)]
pub struct Loaded {
    pub args: Args,
    /// Flags taken from config, as `--flag=value`, for the stderr note.
    pub applied: Vec<String>,
    /// Where they came from, e.g. `~/.rudu.toml, preset hpc`.
    pub origin: String,
    /// Warnings for flags that change in v2.0.0 (see [`deprecations`]).
    pub deprecations: Vec<String>,
}

/// The config file used when `--config` is not given: `$RUDU_CONFIG`, else
/// `~/.rudu.toml`. `None` when `$RUDU_CONFIG` is set but empty, or there is
/// no home directory.
pub fn default_path() -> Option<PathBuf> {
    match std::env::var_os(ENV_VAR) {
        Some(v) if v.is_empty() => None,
        Some(v) => Some(PathBuf::from(v)),
        None => std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(FILE_NAME)),
    }
}

/// Parses the process's command line, applying the config file.
///
/// Exits like `Args::parse` on a command-line error, `--help` or `--version`;
/// returns an error for a bad config file.
pub fn parse() -> Result<Loaded> {
    parse_from(std::env::args_os()).map_err(|e| match e.downcast::<clap::Error>() {
        Ok(clap_error) => clap_error.exit(),
        Err(e) => e,
    })
}

/// [`parse`] for an explicit argument list (the first item is the program).
///
/// Command-line errors (and `--help`/`--version`) are returned as a
/// [`clap::Error`] inside the `anyhow::Error`, for the caller to `exit()`.
pub fn parse_from<I, T>(argv: I) -> Result<Loaded>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let argv: Vec<OsString> = argv.into_iter().map(Into::into).collect();
    let matches = Args::command().try_get_matches_from(&argv)?;
    let plain = Args::from_arg_matches(&matches)?;

    let unchanged = |args| Loaded {
        args,
        applied: Vec::new(),
        origin: String::new(),
        deprecations: deprecations(&matches),
    };
    if plain.command.is_some() || plain.init_config {
        return Ok(unchanged(plain));
    }

    // Which file, if any.
    let path = if plain.no_config {
        None
    } else if let Some(explicit) = &plain.config {
        if !explicit.exists() {
            bail!("config file {} does not exist", explicit.display());
        }
        Some(explicit.clone())
    } else {
        default_path().filter(|p| p.exists())
    };

    let file = match &path {
        Some(p) => Some(ConfigFile::load(p)?),
        None => None,
    };
    let builtin = ConfigFile::parse(BUILTIN_PRESETS, Path::new("<built-in presets>"))
        .expect("built-in presets parse");

    // [defaults], then the preset on top: later entries replace earlier ones.
    let mut settings: Vec<(String, toml::Value)> = Vec::new();
    let mut origin = Vec::new();
    if let Some(file) = &file {
        settings.extend(file.defaults.iter().cloned());
        origin.push(display_path(&file.path));
    }
    if let Some(name) = &plain.preset {
        let preset = file
            .as_ref()
            .and_then(|f| f.presets.iter().find(|(n, _)| n == name))
            .or_else(|| builtin.presets.iter().find(|(n, _)| n == name));
        let Some((_, values)) = preset else {
            let mut known: Vec<&str> = builtin
                .presets
                .iter()
                .chain(file.iter().flat_map(|f| f.presets.iter()))
                .map(|(n, _)| n.as_str())
                .collect();
            known.sort_unstable();
            known.dedup();
            bail!(
                "unknown preset '{}' (available: {})",
                name,
                known.join(", ")
            );
        };
        for (key, value) in values {
            settings.retain(|(k, _)| k != key);
            settings.push((key.clone(), value.clone()));
        }
        origin.push(format!("preset {name}"));
    }
    let origin = origin.join(", ");

    if settings.is_empty() {
        return Ok(unchanged(plain));
    }

    let cmd = Args::command();
    let mut applied = Vec::new();
    for (key, value) in &settings {
        let tokens = to_flags(&cmd, key, value).with_context(|| format!("in {origin}"))?;
        let arg = cmd
            .get_arguments()
            .find(|a| a.get_long() == Some(key.as_str()))
            .expect("to_flags checked the key");
        if matches.value_source(arg.get_id().as_str()) == Some(ValueSource::CommandLine) {
            continue;
        }
        applied.extend(tokens);
    }

    // Config flags go before a `--`, after which everything is positional.
    let split = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    let mut full = argv[..split].to_vec();
    full.extend(applied.iter().map(OsString::from));
    full.extend_from_slice(&argv[split..]);

    let with_config = |e: clap::Error| {
        anyhow::anyhow!(
            "{} (with {}: {})",
            e.to_string().trim_end().trim_start_matches("error: "),
            origin,
            applied.join(" ")
        )
    };
    let full_matches = Args::command()
        .try_get_matches_from(&full)
        .map_err(with_config)?;
    let args = Args::from_arg_matches(&full_matches).map_err(with_config)?;
    Ok(Loaded {
        args,
        deprecations: deprecations(&full_matches),
        applied,
        origin,
    })
}

/// Warnings for flags used on this run that change in v2.0.0, each naming
/// the replacement. Empty when nothing deprecated was used.
///
/// Values from the config file count too: they are the same flags.
pub fn deprecations(matches: &clap::ArgMatches) -> Vec<String> {
    let mut out = Vec::new();
    let given = |m: &clap::ArgMatches, id: &str| {
        matches!(
            m.value_source(id),
            Some(ValueSource::CommandLine | ValueSource::EnvVariable)
        )
    };
    // `--exclude a b` (several values after one flag) becomes an error: today
    // it swallows a following path, as in `--exclude .git /data`.
    let sub = matches.subcommand().map(|(_, m)| m);
    for m in std::iter::once(matches).chain(sub) {
        if m.try_get_raw_occurrences("exclude")
            .ok()
            .flatten()
            .is_some_and(|mut occ| occ.any(|values| values.count() > 1))
        {
            out.push(
                "--exclude with several values (--exclude a b): \
                 v2.0.0 takes one value per flag, so repeat it (--exclude a --exclude b)"
                    .to_string(),
            );
        }
    }
    if sub.is_some() {
        return out;
    }
    if given(matches, "show_files") {
        out.push("--show-files: v2.0.0 removes it; use --no-files to hide files".to_string());
    }
    if given(matches, "output")
        && !given(matches, "format")
        && let Some(path) = matches.get_one::<PathBuf>("output")
        && !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
    {
        out.push(format!(
            "--output without --format writes CSV; v2.0.0 chooses the format from the \
             file extension instead. Add --format csv to keep CSV in {}",
            path.display()
        ));
    }
    for (id, flag) in [
        ("threads_strategy", "--threads-strategy"),
        ("memory_check_interval_ms", "--memory-check-interval-ms"),
    ] {
        if given(matches, id) {
            out.push(format!(
                "{flag} is an undocumented experimental flag and is removed or replaced \
                 in v2.0.0"
            ));
        }
    }
    out
}

/// A parsed config file.
struct ConfigFile {
    path: PathBuf,
    /// `[defaults]`, keys normalised to flag names.
    defaults: Vec<(String, toml::Value)>,
    /// `[presets.NAME]`, in file order.
    presets: Vec<(String, Vec<(String, toml::Value)>)>,
}

impl ConfigFile {
    fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file {}", path.display()))?;
        Self::parse(&text, path)
    }

    fn parse(text: &str, path: &Path) -> Result<Self> {
        let shown = display_path(path);
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| anyhow::anyhow!("{}: {}", shown, e.to_string().trim()))?;

        let mut out = ConfigFile {
            path: path.to_path_buf(),
            defaults: Vec::new(),
            presets: Vec::new(),
        };
        for (key, value) in table {
            match (key.as_str(), value) {
                ("defaults", toml::Value::Table(t)) => out.defaults = settings(t),
                ("presets", toml::Value::Table(presets)) => {
                    for (name, value) in presets {
                        let toml::Value::Table(t) = value else {
                            bail!("{shown}: [presets.{name}] must be a table");
                        };
                        out.presets.push((name, settings(t)));
                    }
                }
                ("defaults" | "presets", _) => bail!("{shown}: '{key}' must be a table"),
                _ => bail!(
                    "{shown}: unknown top-level key '{key}' (expected [defaults] or \
                     [presets.NAME]; flags go inside one of them)"
                ),
            }
        }

        // Check every key now, including ones the command line overrides on
        // this run, so a typo is reported the first time, not the day it
        // stops being overridden.
        let cmd = Args::command();
        for (key, value) in out.defaults.iter() {
            to_flags(&cmd, key, value).with_context(|| format!("{shown}: [defaults]"))?;
        }
        for (name, values) in &out.presets {
            for (key, value) in values {
                to_flags(&cmd, key, value).with_context(|| format!("{shown}: [presets.{name}]"))?;
            }
        }
        Ok(out)
    }
}

/// Table entries with keys normalised to flag names (`show_owner` →
/// `show-owner`).
fn settings(table: toml::Table) -> Vec<(String, toml::Value)> {
    table
        .into_iter()
        .map(|(k, v)| (k.replace('_', "-"), v))
        .collect()
}

/// `~/.rudu.toml` rather than the full home path, for messages.
fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

/// The command-line flags that config `key = value` stands for.
fn to_flags(cmd: &clap::Command, key: &str, value: &toml::Value) -> Result<Vec<String>> {
    if NOT_CONFIGURABLE.contains(&key) {
        bail!("'{key}' cannot be set in a config file");
    }
    let Some(arg) = cmd.get_arguments().find(|a| a.get_long() == Some(key)) else {
        bail!("unknown setting '{key}' (keys are rudu's long flag names)");
    };

    match arg.get_action() {
        ArgAction::SetTrue => match value {
            toml::Value::Boolean(true) => Ok(vec![format!("--{key}")]),
            // Off is the default for every such flag: nothing to pass.
            toml::Value::Boolean(false) => Ok(Vec::new()),
            _ => bail!("'{key}' must be true or false"),
        },
        ArgAction::Set => Ok(vec![format!("--{key}={}", scalar(key, value)?)]),
        ArgAction::Append => {
            let items: Vec<&toml::Value> = match value {
                toml::Value::Array(items) => items.iter().collect(),
                single => vec![single],
            };
            items
                .into_iter()
                .map(|v| Ok(format!("--{key}={}", scalar(key, v)?)))
                .collect()
        }
        _ => bail!("'{key}' cannot be set in a config file"),
    }
}

/// A single config value as flag text.
fn scalar(key: &str, value: &toml::Value) -> Result<String> {
    Ok(match value {
        toml::Value::String(s) => s.clone(),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        _ => bail!("'{key}' must be a string, number or boolean"),
    })
}

/// `--init-config`: writes [`STARTER`] to `path`, never overwriting.
pub fn init(path: &Path) -> Result<()> {
    if path.exists() {
        bail!(
            "{} already exists; remove it first to write a fresh starter file",
            path.display()
        );
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    // create_new: never clobber a file that appeared since the check above.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    std::io::Write::write_all(&mut file, STARTER.as_bytes())
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::SortKey;
    use tempfile::TempDir;

    fn with_config(text: &str, argv: &[&str]) -> Result<Loaded> {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("rudu.toml");
        std::fs::write(&path, text).unwrap();
        let mut full = vec![
            "rudu".to_string(),
            "--config".into(),
            path.display().to_string(),
        ];
        full.extend(argv.iter().map(|s| s.to_string()));
        parse_from(full)
    }

    #[test]
    fn test_deprecations_name_each_flag_that_changes_in_2_0() {
        let warn = |argv: &[&str]| {
            let mut full = vec!["rudu", "--no-config"];
            full.extend_from_slice(argv);
            parse_from(full).unwrap().deprecations
        };
        assert!(warn(&[]).is_empty());
        assert!(warn(&["--exclude", "a", "--exclude=b", "/data"]).is_empty());
        assert!(warn(&["--output", "x.csv"]).is_empty());
        assert!(warn(&["--output", "x.json", "--format", "json"]).is_empty());
        assert!(warn(&["--no-files"]).is_empty());

        let all = warn(&[
            "--exclude",
            "a",
            "b",
            "--show-files",
            "false",
            "--output",
            "x.out",
            "--memory-check-interval-ms",
            "100",
        ]);
        assert_eq!(all.len(), 4, "{all:#?}");
        assert!(all[0].contains("--exclude"));
        assert!(all[1].contains("--no-files"));
        assert!(all[2].contains("--format csv"));
        assert!(all[3].contains("--memory-check-interval-ms"));

        // Subcommands too, and values from the config file.
        let rm = parse_from(["rudu", "rm", "x", "--exclude", "a", "b"]).unwrap();
        assert_eq!(rm.deprecations.len(), 1);
        let loaded = with_config("[defaults]\nshow-files = false\n", &[]).unwrap();
        assert_eq!(loaded.deprecations.len(), 1);
        assert!(!loaded.args.show_files);
    }

    #[test]
    fn test_defaults_apply_and_the_command_line_wins() {
        let text = r#"
            [defaults]
            sort = "size"
            depth = 3
            show_owner = true
            exclude = [".git", "node_modules"]
            min-size = "10MB"
        "#;
        let loaded = with_config(text, &[]).unwrap();
        assert_eq!(loaded.args.sort, SortKey::Size);
        assert_eq!(loaded.args.depth, Some(3));
        assert!(loaded.args.show_owner);
        assert_eq!(loaded.args.exclude, [".git", "node_modules"]);
        assert_eq!(loaded.args.min_size, Some(10_000_000));
        assert!(loaded.applied.contains(&"--depth=3".to_string()));

        // A flag on the command line replaces the key entirely, lists too.
        let loaded = with_config(text, &["/data", "--depth", "1", "--exclude", "x"]).unwrap();
        assert_eq!(loaded.args.depth, Some(1));
        assert_eq!(loaded.args.exclude, ["x"]);
        assert_eq!(loaded.args.path, PathBuf::from("/data"));
        assert_eq!(loaded.args.sort, SortKey::Size);
    }

    #[test]
    fn test_presets_layer_over_defaults() {
        let text = r#"
            [defaults]
            sort = "name"
            depth = 5
            [presets.mine]
            sort = "size"
        "#;
        let loaded = with_config(text, &["--preset", "mine"]).unwrap();
        assert_eq!(loaded.args.sort, SortKey::Size);
        assert_eq!(loaded.args.depth, Some(5));
        assert!(loaded.origin.ends_with("preset mine"));

        // Built-in presets work without any file, and a file can replace them.
        let builtin = parse_from(["rudu", "--no-config", "--preset", "dev"]).unwrap();
        assert!(builtin.args.auto_exclude);
        assert_eq!(builtin.args.depth, Some(1));
        let replaced = with_config("[presets.dev]\ndepth = 4\n", &["--preset", "dev"]).unwrap();
        assert_eq!(replaced.args.depth, Some(4));
        assert!(!replaced.args.auto_exclude);

        let err = with_config(text, &["--preset", "nope"]).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("unknown preset 'nope'"), "{msg}");
        assert!(msg.contains("dev, hpc, mine"), "{msg}");
    }

    #[test]
    fn test_bad_config_is_reported_with_its_source() {
        for (text, expect) in [
            ("[defaults]\ndpeth = 2\n", "unknown setting 'dpeth'"),
            ("[defaults]\npreset = \"hpc\"\n", "cannot be set"),
            ("[defaults]\nshow-owner = \"yes\"\n", "true or false"),
            (
                "[defaults]\nsort = [\"size\"]\n",
                "string, number or boolean",
            ),
            ("depth = 2\n", "unknown top-level key 'depth'"),
            ("[defaults\n", "rudu.toml"),
        ] {
            let msg = format!("{:#}", with_config(text, &[]).unwrap_err());
            assert!(msg.contains(expect), "{text:?}: {msg}");
        }
        // A value clap rejects names the config it came from.
        let msg = format!(
            "{:#}",
            with_config("[defaults]\nsort = \"sideways\"\n", &[]).unwrap_err()
        );
        assert!(msg.contains("--sort=sideways"), "{msg}");
        assert!(msg.contains("rudu.toml"), "{msg}");

        // Typos are caught even when the command line overrides the key.
        assert!(with_config("[defaults]\nsort = 3.5\nbogus = 1\n", &["--sort", "size"]).is_err());
    }

    #[test]
    fn test_config_never_applies_to_rm_or_with_no_config() {
        // `--config` is a scan flag, so clap rejects it next to `rm`...
        let err = with_config("[defaults]\ndepth = 2\n", &["rm", "/tmp/x"]).unwrap_err();
        assert!(err.downcast_ref::<clap::Error>().is_some());
        // ...and a plain `rm` returns before any config is looked at.
        let loaded = parse_from(["rudu", "rm", "/tmp/x"]).unwrap();
        assert!(loaded.applied.is_empty());

        let loaded = parse_from(["rudu", "--no-config"]).unwrap();
        assert!(loaded.applied.is_empty());
        assert!(parse_from(["rudu", "--no-config", "--config", "x.toml"]).is_err());
    }

    #[test]
    fn test_values_after_a_double_dash_stay_positional() {
        let loaded = with_config("[defaults]\nsort = \"size\"\n", &["--", "-odd-name"]).unwrap();
        assert_eq!(loaded.args.path, PathBuf::from("-odd-name"));
        assert_eq!(loaded.args.sort, SortKey::Size);
    }

    #[test]
    fn test_starter_and_builtins_are_valid_and_init_never_overwrites() {
        ConfigFile::parse(STARTER, Path::new("starter")).unwrap();
        ConfigFile::parse(BUILTIN_PRESETS, Path::new("builtin")).unwrap();

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("nested/rudu.toml");
        init(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), STARTER);
        assert!(init(&path).is_err());
    }
}
