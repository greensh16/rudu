//! End-to-end tests for the v1.9.1 features. Each spawns the real binary with
//! no config file and a private cache directory.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn rudu(args: &[&str], cache: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rudu"))
        .env("RUDU_CONFIG", "")
        .env("RUDU_CACHE_DIR", cache)
        .args(args)
        .output()
        .unwrap()
}

fn stdout_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "rudu failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// `path` (relative to `root`) → `field` for every entry.
fn by_path(
    doc: &serde_json::Value,
    root: &Path,
    field: &str,
) -> std::collections::BTreeMap<String, serde_json::Value> {
    doc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let p = Path::new(e["path"].as_str().unwrap());
            let rel = p.strip_prefix(root).unwrap().display().to_string();
            (rel, e[field].clone())
        })
        .collect()
}

/// root/{a/{x,y,deep/{z}}, b/{w}}
fn tree() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    for f in ["a/x", "a/y", "a/deep/z", "b/w"] {
        let p = root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"data").unwrap();
    }
    tmp
}

#[test]
fn show_inodes_is_right_after_a_cache_written_without_it() {
    let tmp = tree();
    let root = tmp.path().join("root");
    let cache = TempDir::new().unwrap();
    let r = root.to_str().unwrap();

    let fresh = stdout_json(&rudu(
        &[r, "--format", "json", "--show-inodes", "--no-cache"],
        cache.path(),
    ));
    // A plain run writes the cache…
    stdout_json(&rudu(&[r, "--format", "json"], cache.path()));
    // …and a later --show-inodes run, served from it, must agree.
    let cached = rudu(&[r, "--format", "json", "--show-inodes"], cache.path());
    let stderr = String::from_utf8_lossy(&cached.stderr).to_string();
    let cached = stdout_json(&cached);
    assert!(stderr.contains("Cache stats: 2 hits"), "{stderr}");

    let want = by_path(&fresh, &root, "inodes");
    assert_eq!(want["a"], 3);
    assert_eq!(by_path(&cached, &root, "inodes"), want);
}

#[test]
fn count_only_counts_inodes_without_sizes() {
    let tmp = tree();
    let root = tmp.path().join("root");
    let cache = TempDir::new().unwrap();
    let doc = stdout_json(&rudu(
        &[root.to_str().unwrap(), "--count-only", "--format", "json"],
        cache.path(),
    ));
    let inodes = by_path(&doc, &root, "inodes");
    // Directories only; each counts itself and everything beneath it.
    assert_eq!(inodes.len(), 4);
    assert_eq!(inodes[""], 8);
    assert_eq!(inodes["a"], 5);
    assert_eq!(inodes["a/deep"], 2);
    assert_eq!(inodes["b"], 2);
    assert!(doc["entries"][0]["size_bytes"].is_null());
    assert_eq!(doc["summary"]["total_inodes"], 8);
    assert_eq!(doc["summary"]["files"], 4);
    assert!(doc["summary"]["total_bytes"].is_null());

    // Size-based options make no sense without sizes.
    let out = rudu(
        &[root.to_str().unwrap(), "--count-only", "--min-size", "1"],
        cache.path(),
    );
    assert!(!out.status.success());
}

#[test]
fn diff_and_compare_report_what_changed() {
    let tmp = tree();
    let root = tmp.path().join("root");
    let r = root.to_str().unwrap();
    let cache = TempDir::new().unwrap();
    let old = tmp.path().join("old.json");
    let new = tmp.path().join("new.json");
    let save = |to: &Path| {
        let out = rudu(
            &[r, "--format", "json", "--output", to.to_str().unwrap()],
            cache.path(),
        );
        assert!(out.status.success());
    };
    save(&old);
    fs::write(root.join("a/big"), vec![1u8; 100_000]).unwrap();
    fs::remove_file(root.join("b/w")).unwrap();
    save(&new);

    let out = rudu(
        &[
            "diff",
            old.to_str().unwrap(),
            new.to_str().unwrap(),
            "--format",
            "json",
        ],
        cache.path(),
    );
    let doc = stdout_json(&out);
    let changes: Vec<(String, String)> = doc["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["path"].as_str().unwrap().to_string(),
                c["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    // `a` grew by exactly what `a/big` added: equal changes sort by path.
    assert_eq!(changes[0], ("a".into(), "grew".into()), "{changes:?}");
    assert_eq!(changes[1], ("a/big".into(), "new".into()));
    assert!(changes.contains(&("b/w".into(), "gone".into())));

    // --compare on a scan gives the same answer about the root.
    let out = rudu(&[r, "--compare", old.to_str().unwrap()], cache.path());
    assert!(out.status.success());
    let table = String::from_utf8_lossy(&out.stdout);
    assert!(table.contains("a/big"), "{table}");

    // A missing baseline fails before scanning.
    let out = rudu(&[r, "--compare", "/nonexistent.json"], cache.path());
    assert!(!out.status.success());
}

#[test]
fn dupes_finds_copies_from_the_command_line() {
    let tmp = tree();
    let root = tmp.path().join("root");
    fs::write(root.join("a/blob"), vec![3u8; 50_000]).unwrap();
    fs::write(root.join("b/blob-copy"), vec![3u8; 50_000]).unwrap();
    let cache = TempDir::new().unwrap();
    let doc = stdout_json(&rudu(
        &["dupes", root.to_str().unwrap(), "--format", "json"],
        cache.path(),
    ));
    // The 4-byte "data" files are duplicates too; the blob reclaims most.
    assert_eq!(doc["groups"][0]["size"], 50_000);
    assert_eq!(doc["groups"][0]["paths"].as_array().unwrap().len(), 2);
    assert_eq!(doc["groups"][1]["paths"].as_array().unwrap().len(), 4);

    let out = rudu(
        &["dupes", root.to_str().unwrap(), "--estimate"],
        cache.path(),
    );
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("would be read"));
}

#[test]
fn types_summary_in_json() {
    let tmp = tree();
    let root = tmp.path().join("root");
    fs::write(root.join("a/run.nc"), vec![0u8; 40_000]).unwrap();
    let cache = TempDir::new().unwrap();
    let doc = stdout_json(&rudu(
        &[
            root.to_str().unwrap(),
            "--types",
            "--format",
            "json",
            "--no-cache",
        ],
        cache.path(),
    ));
    let types = doc["summary"]["types"].as_array().unwrap();
    assert_eq!(types[0]["ext"], "nc");
    assert_eq!(types[1]["ext"], "(none)");
    assert_eq!(types[1]["files"], 4);
}

#[test]
fn no_files_hides_files_and_deprecated_flags_warn() {
    let tmp = tree();
    let root = tmp.path().join("root");
    let cache = TempDir::new().unwrap();
    let out = rudu(
        &[root.to_str().unwrap(), "--no-files", "--format", "json"],
        cache.path(),
    );
    let doc = stdout_json(&out);
    assert!(
        doc["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["entry_type"] == "DIR")
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("v2.0.0"));

    let out = rudu(
        &[root.to_str().unwrap(), "--show-files", "false"],
        cache.path(),
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("use --no-files"));
}

#[test]
fn memory_limit_auto_without_a_cgroup_limit_runs_unlimited() {
    // On a developer machine or CI runner there is usually no cgroup memory
    // limit; when there is one, the chosen limit is reported instead.
    let tmp = tree();
    let cache = TempDir::new().unwrap();
    let out = rudu(
        &[
            tmp.path().join("root").to_str().unwrap(),
            "--memory-limit",
            "auto",
        ],
        cache.path(),
    );
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--memory-limit auto: no cgroup memory limit found")
            || stderr.contains("of the") && stderr.contains("cgroup limit"),
        "{stderr}"
    );
}
