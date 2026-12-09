//! End-to-end tests of `rudu rm` through the real binary.
//!
//! The engine itself is covered by `src/remove/tests.rs`; these check the
//! command-line contract — above all, that nothing is deleted without --yes.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn rudu(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rudu"))
        // Hermetic: never pick up the developer's own ~/.rudu.toml.
        .env("RUDU_CONFIG", "")
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run rudu")
}

fn tree() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("victim");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("small.txt"), b"hi").unwrap();
    fs::write(root.join("sub/big.bin"), vec![0u8; 200_000]).unwrap();
    tmp
}

#[test]
fn without_yes_nothing_is_deleted() {
    let tmp = tree();
    let out = rudu(&["rm", "victim"], tmp.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Dry run"), "{stderr}");
    assert!(
        stderr.contains("Would remove 2 files and 2 directories"),
        "{stderr}"
    );
    assert!(tmp.path().join("victim/sub/big.bin").exists());
}

#[test]
fn yes_removes_the_tree() {
    let tmp = tree();
    let out = rudu(&["rm", "--yes", "victim"], tmp.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!tmp.path().join("victim").exists());
}

#[test]
fn filters_and_list_print_only_matching_files() {
    let tmp = tree();
    let out = rudu(
        &["rm", "--yes", "--list", "--min-size", "100KB", "victim"],
        tmp.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "victim/sub/big.bin"
    );
    assert!(!tmp.path().join("victim/sub/big.bin").exists());
    assert!(tmp.path().join("victim/small.txt").exists());
    assert!(tmp.path().join("victim/sub").is_dir());
}

#[test]
fn dangerous_or_missing_paths_are_refused_before_anything_is_deleted() {
    let tmp = tree();
    for args in [
        &["rm", "--yes", "."][..],
        &["rm", "--yes", "victim/.."],
        &["rm", "--yes", "/"],
        // One bad path stops the whole run, including the good one before it.
        &["rm", "--yes", "victim", "no-such-dir"],
        &["rm", "--yes", "victim", "victim/sub"],
        // Paths are required: never a silent default of `.`.
        &["rm", "--yes"],
    ] {
        let out = rudu(args, tmp.path());
        assert!(!out.status.success(), "{args:?} should fail");
        assert!(tmp.path().join("victim/sub/big.bin").exists(), "{args:?}");
    }
}
