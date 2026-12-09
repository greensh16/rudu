//! Interrupt handling. Its own test binary — its own process — because the
//! interrupt flag is process-global and would stop every concurrent scan in a
//! shared binary. The tests here run one at a time under `LOCK`.

use rudu::cli::Args;
use rudu::interrupt;
use rudu::scan::scan_files_and_dirs;
use rudu::utils::build_exclude_matcher;
use std::fs;
use std::sync::Mutex;
use tempfile::TempDir;

static LOCK: Mutex<()> = Mutex::new(());

/// Cache files (not directories) under `dir`.
fn cache_files(dir: &std::path::Path) -> usize {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .count()
}

#[test]
fn the_handler_records_a_real_signal() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    interrupt::reset();
    interrupt::install();
    assert!(!interrupt::requested());
    // Delivered synchronously to this thread before raise returns. One
    // signal only: a second would `_exit` the test process, by design.
    unsafe { libc::raise(libc::SIGTERM) };
    assert!(interrupt::requested());
    assert_eq!(interrupt::exit_status(), Some(128 + libc::SIGTERM));
    interrupt::reset();
}

#[test]
fn an_interrupted_scan_is_partial_and_saves_no_cache() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    for i in 0..50 {
        let d = root.join(format!("d{i}"));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("f"), b"x").unwrap();
    }
    let cache = TempDir::new().unwrap();
    // SAFETY: this binary's tests are serialised by LOCK, and nothing else in
    // the process reads the environment concurrently.
    unsafe { std::env::set_var("RUDU_CACHE_DIR", cache.path()) };

    let matcher = build_exclude_matcher(&[]).unwrap();
    let args = Args::default();

    interrupt::reset();
    interrupt::simulate(libc::SIGINT);
    let result = scan_files_and_dirs(&root, &args, &matcher, args.sort).unwrap();
    interrupt::reset();

    assert!(result.interrupted);
    assert!(result.partial());
    // Interrupted before the walk took its first entry: nothing to report,
    // and nothing saved.
    assert!(result.entries.is_empty());
    assert_eq!(cache_files(cache.path()), 0);

    // The same scan uninterrupted is complete and does save a cache.
    let result = scan_files_and_dirs(&root, &args, &matcher, args.sort).unwrap();
    assert!(!result.interrupted);
    assert_eq!(result.entries.len(), 101);
    assert_eq!(cache_files(cache.path()), 1);
    unsafe { std::env::remove_var("RUDU_CACHE_DIR") };
}
