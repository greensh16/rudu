use super::*;
use crate::utils::{build_exclude_matcher, expand_exclude_patterns};
use std::os::unix::fs::symlink;
use tempfile::TempDir;

fn opts(delete: bool) -> Options {
    Options {
        delete,
        older_than: None,
        modified_before: None,
        modified_since: None,
        min_size: None,
        max_size: None,
        exclude: GlobSet::empty(),
        remove_empty_dirs: false,
        now: atime::now_unix(),
        progress: false,
    }
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// root/{a.txt, big.bin, sub/{b.txt, deeper/c.txt}, empty/}
fn tree() -> (TempDir, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    write(&root.join("a.txt"), 10);
    write(&root.join("big.bin"), 200_000);
    write(&root.join("sub/b.txt"), 10);
    write(&root.join("sub/deeper/c.txt"), 10);
    fs::create_dir_all(root.join("empty")).unwrap();
    (tmp, root)
}

fn disk(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(path).unwrap().blocks() * 512
}

#[test]
fn dry_run_counts_everything_and_deletes_nothing() {
    let (_tmp, root) = tree();
    let expected_bytes: u64 = walkdir::WalkDir::new(&root)
        .into_iter()
        .map(|e| disk(e.unwrap().path()))
        .sum();

    let mut listed = Vec::new();
    let out = run(
        std::slice::from_ref(&root),
        &opts(false),
        Some(&mut listed as &mut (dyn Write + Send)),
    );

    assert_eq!((out.files, out.dirs), (4, 4));
    assert_eq!(out.bytes, Some(expected_bytes));
    assert_eq!(out.error_count, 0);
    assert!(root.join("sub/deeper/c.txt").exists());
    let listed = String::from_utf8(listed).unwrap();
    assert_eq!(listed.lines().count(), 8);
    assert!(listed.lines().any(|l| Path::new(l) == root));
}

#[test]
fn whole_tree_mode_removes_the_root() {
    let (_tmp, root) = tree();
    let out = run(std::slice::from_ref(&root), &opts(true), None);
    assert_eq!((out.files, out.dirs, out.error_count), (4, 4, 0));
    // A real unfiltered run skips the per-file lstat, so it cannot know bytes.
    assert_eq!(out.bytes, None);
    assert!(!root.exists());
}

#[test]
fn a_single_file_root_is_removed() {
    let (_tmp, root) = tree();
    let file = root.join("a.txt");
    let out = run(std::slice::from_ref(&file), &opts(true), None);
    assert_eq!((out.files, out.dirs), (1, 0));
    assert!(!file.exists());
    assert!(root.join("big.bin").exists());
}

/// Backdates a file's mtime. Unlike atime, mtime is not reset by Spotlight, so
/// this is safe on macOS too.
fn set_mtime_days_ago(path: &Path, days: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

#[test]
fn modified_before_removes_only_files_untouched_since() {
    let (_tmp, root) = tree();
    set_mtime_days_ago(&root.join("a.txt"), 400);
    set_mtime_days_ago(&root.join("sub/deeper/c.txt"), 400);
    let now = atime::now_unix();
    let o = Options {
        modified_before: Some(now - 365 * 86_400),
        ..opts(true)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    assert_eq!((out.files, out.dirs), (2, 0));
    assert!(!root.join("a.txt").exists());
    assert!(!root.join("sub/deeper/c.txt").exists());
    assert!(root.join("big.bin").exists());
    assert!(root.join("sub/b.txt").exists());

    // The complement: modified within the year.
    let (_tmp, root) = tree();
    set_mtime_days_ago(&root.join("a.txt"), 400);
    let o = Options {
        modified_since: Some(now - 365 * 86_400),
        ..opts(false)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    assert_eq!((out.files, out.not_matched), (3, 1));
}

#[test]
fn filters_remove_only_matching_files_and_keep_directories() {
    let (_tmp, root) = tree();
    let o = Options {
        min_size: Some(100_000),
        ..opts(true)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    assert_eq!((out.files, out.dirs), (1, 0));
    assert_eq!(out.not_matched, 3);
    assert!(!root.join("big.bin").exists());
    assert!(root.join("a.txt").exists());
    assert!(root.join("empty").is_dir());
}

#[test]
fn remove_empty_dirs_prunes_emptied_dirs_but_never_the_root() {
    let (_tmp, root) = tree();
    let o = Options {
        max_size: Some(50_000),
        remove_empty_dirs: true,
        ..opts(true)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    // a.txt, b.txt, c.txt; then deeper/, sub/, and the already-empty empty/.
    assert_eq!((out.files, out.dirs, out.error_count), (3, 3, 0));
    assert!(root.is_dir());
    assert!(root.join("big.bin").exists());
    assert!(!root.join("sub").exists());
    assert!(!root.join("empty").exists());
}

#[test]
fn older_than_selects_by_access_age() {
    let (_tmp, root) = tree();
    let old = root.join("sub/b.txt");
    let now = atime::now_unix();
    let atime = libc::timeval {
        tv_sec: (now - 200 * 86_400) as _,
        tv_usec: 0,
    };
    let times = [atime, atime];
    let c = CString::new(old.as_os_str().as_bytes()).unwrap();
    // SAFETY: valid path and a two-element timeval array.
    assert_eq!(unsafe { libc::utimes(c.as_ptr(), times.as_ptr()) }, 0);

    let o = Options {
        older_than: Some(100),
        now,
        ..opts(true)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    assert_eq!(out.files, 1);
    assert!(!old.exists());
    assert!(root.join("a.txt").exists());
}

#[test]
fn exclude_protects_matches_and_their_ancestors() {
    let (_tmp, root) = tree();
    let o = Options {
        exclude: build_exclude_matcher(&expand_exclude_patterns(&["deeper".into()])).unwrap(),
        ..opts(true)
    };
    let out = run(std::slice::from_ref(&root), &o, None);
    assert_eq!(out.excluded, 1);
    assert_eq!(out.error_count, 0);
    assert!(root.join("sub/deeper/c.txt").exists());
    assert!(!root.join("sub/b.txt").exists());
    assert!(!root.join("big.bin").exists());
}

#[test]
fn symlinks_are_removed_never_followed() {
    let tmp = TempDir::new().unwrap();
    let outside = tmp.path().join("outside");
    write(&outside.join("precious.txt"), 10);
    let root = tmp.path().join("root");
    fs::create_dir(&root).unwrap();
    symlink(&outside, root.join("to_dir")).unwrap();
    symlink(outside.join("precious.txt"), root.join("to_file")).unwrap();
    let top_link = tmp.path().join("top_link");
    symlink(&outside, &top_link).unwrap();

    let out = run(&[root.clone(), top_link.clone()], &opts(true), None);
    assert_eq!(out.error_count, 0);
    assert!(!root.exists());
    assert!(fs::symlink_metadata(&top_link).is_err());
    assert!(outside.join("precious.txt").exists());
}

#[test]
fn hard_links_count_once_toward_bytes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    write(&root.join("data"), 100_000);
    fs::hard_link(root.join("data"), root.join("link")).unwrap();
    let out = run(std::slice::from_ref(&root), &opts(false), None);
    assert_eq!(out.files, 2);
    assert_eq!(out.bytes, Some(disk(&root) + disk(&root.join("data"))));
}

#[test]
fn deep_trees_do_not_overflow() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("root");
    let mut p = root.clone();
    for _ in 0..100 {
        p.push("d");
    }
    write(&p.join("f"), 1);
    let out = run(std::slice::from_ref(&root), &opts(true), None);
    assert_eq!((out.files, out.dirs, out.error_count), (1, 101, 0));
    assert!(!root.exists());
}

#[test]
fn unreadable_directories_are_reported_and_the_rest_removed() {
    use std::os::unix::fs::PermissionsExt;
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return; // root ignores permissions
    }
    let (_tmp, root) = tree();
    let locked = root.join("sub/deeper");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let out = run(std::slice::from_ref(&root), &opts(true), None);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(out.error_count, 1);
    assert!(out.errors[0].contains("deeper"), "{:?}", out.errors);
    assert!(locked.join("c.txt").exists());
    assert!(!root.join("big.bin").exists());
    assert!(!root.join("sub/b.txt").exists());
}

#[test]
fn validate_roots_refuses_dangerous_and_overlapping_paths() {
    let (_tmp, root) = tree();
    let sub = root.join("sub");
    for bad in ["/", ".", "..", "./", "a/..", "a/."] {
        assert!(validate_roots(&[PathBuf::from(bad)]).is_err(), "{bad}");
    }
    assert!(validate_roots(&[root.join("missing")]).is_err());
    assert!(validate_roots(&[root.clone(), sub.clone()]).is_err());
    assert!(validate_roots(&[sub.clone(), root.clone()]).is_err());
    assert!(validate_roots(&[root.clone(), root.clone()]).is_err());
    assert!(validate_roots(&[sub, root.join("a.txt")]).is_ok());
}
