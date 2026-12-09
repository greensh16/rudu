//! End-to-end tests for the v1.8.0 features: modification-time filters, the
//! config file, and error reporting. Each spawns the real binary.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

/// Runs rudu with no config file unless the test sets `RUDU_CONFIG` itself,
/// and a private cache directory.
fn rudu(args: &[&str], env: &[(&str, &Path)], cache: &Path) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rudu"));
    cmd.env("RUDU_CONFIG", "").env("RUDU_CACHE_DIR", cache);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.args(args).output().unwrap()
}

fn stdout_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "rudu failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Backdates a file's mtime. mtime, unlike atime, is not reset by Spotlight.
fn set_mtime_days_ago(path: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

/// root/{stale/{a,b}, active/{old,new}}: `stale` untouched for 400 days,
/// `active` holding one 400-day-old file and one new one.
fn tree() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    for f in ["stale/a", "stale/b", "active/old", "active/new"] {
        let p = root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"data").unwrap();
    }
    for f in ["stale/a", "stale/b", "active/old"] {
        set_mtime_days_ago(&root.join(f), 400);
    }
    // Directory mtimes too: creating the files above set them to now.
    for d in ["stale", "active"] {
        let t = SystemTime::now() - Duration::from_secs(400 * 86_400);
        fs::File::open(root.join(d))
            .unwrap()
            .set_modified(t)
            .unwrap();
    }
    tmp
}

fn paths(doc: &serde_json::Value, root: &Path) -> Vec<String> {
    let mut v: Vec<String> = doc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            Path::new(e["path"].as_str().unwrap())
                .strip_prefix(root)
                .unwrap()
                .display()
                .to_string()
        })
        .collect();
    v.sort();
    v
}

#[test]
fn modified_filters_end_to_end() {
    let tmp = tree();
    let cache = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let r = root.to_str().unwrap();

    let doc = stdout_json(&rudu(
        &[r, "--format", "json", "--modified-before", "1y"],
        &[],
        cache.path(),
    ));
    assert_eq!(
        paths(&doc, &root),
        ["active/old", "stale", "stale/a", "stale/b"]
    );
    // The flag implies --show-mtime and is echoed in scan_info.
    assert_eq!(doc["scan_info"]["show_mtime"], true);
    assert_eq!(doc["scan_info"]["filters"]["modified_before"]["spec"], "1y");
    let stale = doc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"].as_str().unwrap().ends_with("stale"))
        .unwrap();
    assert!(stale["mtime_unix"].as_u64().is_some());
    assert!(stale["mtime"].as_str().unwrap().len() == 16, "{stale}");

    let doc = stdout_json(&rudu(
        &[r, "--format", "json", "--modified-since", "30d"],
        &[],
        cache.path(),
    ));
    assert_eq!(paths(&doc, &root), ["", "active", "active/new"]);

    // Without the flag, the mtime columns are present but empty.
    let doc = stdout_json(&rudu(&[r, "--format", "json"], &[], cache.path()));
    assert!(doc["entries"][0]["mtime"].is_null());
    assert_eq!(doc["summary"]["errors"]["count"], 0);
}

#[test]
fn mtime_survives_a_cache_hit_run() {
    let tmp = tree();
    let cache = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let r = root.to_str().unwrap();
    let args = [r, "--format", "json", "--show-mtime", "--sort", "name"];

    let first = stdout_json(&rudu(&args, &[], cache.path()));
    let second_out = rudu(&args, &[], cache.path());
    assert!(String::from_utf8_lossy(&second_out.stderr).contains("hits"));
    let second = stdout_json(&second_out);
    assert!(second["summary"]["cache_hits"].as_u64().unwrap() > 0);
    assert_eq!(first["entries"], second["entries"]);
}

#[test]
fn config_file_defaults_presets_and_override() {
    let tmp = tree();
    let cache = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let r = root.to_str().unwrap();
    let cfg_dir = TempDir::new().unwrap();
    let cfg = cfg_dir.path().join("rudu.toml");
    fs::write(
        &cfg,
        "[defaults]\nformat = \"json\"\ndepth = 1\n\n[presets.old]\nmodified-before = \"1y\"\n",
    )
    .unwrap();
    let env = [("RUDU_CONFIG", cfg.as_path())];

    let out = rudu(&[r], &env, cache.path());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--depth=1"));
    let doc = stdout_json(&out);
    assert_eq!(paths(&doc, &root), ["", "active", "stale"]);

    // A preset layers on top; the command line beats both.
    let doc = stdout_json(&rudu(&[r, "--preset", "old"], &env, cache.path()));
    assert_eq!(paths(&doc, &root), ["stale"]);
    let doc = stdout_json(&rudu(
        &[r, "--preset", "old", "--depth", "2"],
        &env,
        cache.path(),
    ));
    assert_eq!(
        paths(&doc, &root),
        ["active/old", "stale", "stale/a", "stale/b"]
    );

    // --no-config: back to the table.
    let out = rudu(&[r, "--no-config"], &env, cache.path());
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("[DIR]"));

    // A bad file fails before scanning, naming the file.
    fs::write(&cfg, "[defaults]\ndpeth = 1\n").unwrap();
    let out = rudu(&[r], &env, cache.path());
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rudu.toml") && err.contains("dpeth"), "{err}");
}

#[test]
fn init_config_writes_a_starter_that_rudu_accepts() {
    let cache = TempDir::new().unwrap();
    let dir = TempDir::new().unwrap();
    let cfg = dir.path().join("sub/rudu.toml");
    let env = [("RUDU_CONFIG", cfg.as_path())];

    let out = rudu(&["--init-config"], &env, cache.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(cfg.exists());
    // Never overwrites.
    assert!(
        !rudu(&["--init-config"], &env, cache.path())
            .status
            .success()
    );
    // And the starter itself loads cleanly.
    let out = rudu(
        &[dir.path().to_str().unwrap(), "--format", "csv"],
        &env,
        cache.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn unreadable_directories_are_counted_and_reported() {
    // Root can read anything, so there is nothing to observe.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let tmp = tree();
    let cache = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let locked = root.join("stale");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

    let out = rudu(
        &[root.to_str().unwrap(), "--format", "json", "--no-cache"],
        &[],
        cache.path(),
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let doc = stdout_json(&out);
    let errors = &doc["summary"]["errors"];
    assert_eq!(errors["count"], 1, "{errors}");
    assert_eq!(errors["permission_denied"], 1);
    assert_eq!(errors["samples"][0]["operation"], "read_dir");
    assert!(
        errors["samples"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("stale")
    );
    assert!(stderr.contains("could not be read"), "{stderr}");
}
