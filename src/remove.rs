//! `rudu rm`: parallel deletion of directory trees, or of the files in them
//! that match access-age and size filters.
//!
//! # Safety model
//!
//! - **Dry run unless [`Options::delete`].** The same walk runs either way;
//!   without it every removal is counted and listed but never performed.
//! - **Never follows a symlink, and never resolves a path it is deleting
//!   through.** Below each root everything is done relative to an open
//!   directory descriptor: `openat(O_NOFOLLOW | O_DIRECTORY)` to descend,
//!   `fstatat(AT_SYMLINK_NOFOLLOW)` to inspect, `unlinkat` to remove. If a
//!   directory is swapped for a symlink mid-run (a classic `rm -rf` race on
//!   shared storage), the open fails instead of deleting the link's target.
//! - **Stays on one filesystem.** A directory on a different device than its
//!   root (a mount point) is skipped, and so are its ancestors, which can then
//!   never be emptied.
//! - **Always a fresh `lstat`, never the scan cache.** A cached atime is never
//!   newer than the truth, so a cached age over-states it — the safe direction
//!   for a report, and the dangerous one for deletion.
//! - Roots are validated before anything is touched ([`validate_roots`]).
//!
//! # Two modes
//!
//! Without filters (`--older-than`, `--modified-before`, `--modified-since`,
//! `--min-size`, `--max-size`) each root is
//! removed entirely. With filters only *leaves* (files, symlinks, and other
//! non-directories) that match every filter are removed; directories stay,
//! unless [`Options::remove_empty_dirs`] is set, in which case directories
//! that are empty after the run are removed too — never a root.
//!
//! In both modes an entry matching `--exclude` is kept with everything under
//! it, and a directory is only removed once nothing is left inside it.
//!
//! # Parallelism
//!
//! Each directory's entries are read in full, then processed with a rayon
//! parallel iterator: leaves are unlinked and subdirectories recursed into on
//! whichever worker picks them up, so wide and deep trees both spread over the
//! pool. Each directory in progress holds one descriptor, hence
//! [`raise_fd_limit`]. Deep recursion needs stack: see [`WORKER_STACK_SIZE`].
//!
//! Without filters a real run does not `lstat` leaves at all — the directory
//! entry's type is enough to unlink it — which matters on Lustre, where a
//! `stat` of a file asks the object servers for its size. The price is that
//! such a run cannot report bytes freed; the dry run does.

use crate::atime;
use dashmap::DashSet;
use globset::GlobSet;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::ffi::{CStr, CString, OsStr};
use std::fmt::{Display, Write as _};
use std::fs;
use std::io::{self, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Directories nested deeper than this below a root are reported as errors
/// rather than recursed into, so a pathological tree fails cleanly instead of
/// overflowing a worker's stack.
pub const MAX_DEPTH: usize = 2048;

/// Stack size for the rayon workers of an `rm` run.
///
/// Recursion goes one directory level per (fork-join) frame chain; the 2 MiB
/// default is not enough for [`MAX_DEPTH`] levels. This is address space, not
/// memory: only the pages actually touched are ever committed.
pub const WORKER_STACK_SIZE: usize = 64 * 1024 * 1024;

/// Error messages kept for the summary; the rest are only counted.
pub const MAX_REPORTED_ERRORS: usize = 20;

/// What to remove and how.
pub struct Options {
    /// Actually delete. `false` is a dry run.
    pub delete: bool,
    /// Only leaves not accessed for at least this many whole days.
    pub older_than: Option<u64>,
    /// Only leaves last modified before this Unix time (exclusive).
    pub modified_before: Option<u64>,
    /// Only leaves last modified at or after this Unix time.
    pub modified_since: Option<u64>,
    /// Only leaves using at least this much disk (`st_blocks × 512`).
    pub min_size: Option<u64>,
    /// Only leaves using at most this much disk.
    pub max_size: Option<u64>,
    /// Entries matching this are kept, with everything beneath them.
    pub exclude: GlobSet,
    /// With filters: also remove directories left empty, except the roots.
    pub remove_empty_dirs: bool,
    /// Reference instant for `older_than`, in Unix seconds.
    pub now: u64,
    /// Draw a progress spinner on stderr.
    pub progress: bool,
}

impl Options {
    /// Whether any filter was given, i.e. only matching leaves are removed.
    pub fn filtered(&self) -> bool {
        self.older_than.is_some()
            || self.min_size.is_some()
            || self.max_size.is_some()
            || self.modified_before.is_some()
            || self.modified_since.is_some()
    }

    /// Whether every leaf is `lstat`ed, so bytes can be reported. Only a real,
    /// unfiltered run skips it (see the module docs).
    pub fn measures(&self) -> bool {
        !self.delete || self.filtered()
    }

    fn selects(&self, m: &Meta) -> bool {
        let old_enough = self.older_than.is_none_or(|days| {
            m.atime
                .is_some_and(|at| atime::age_days(at, self.now) >= days)
        });
        // Unlike the scan's display filter, an unknown mtime never matches:
        // deletion must only ever act on what it could check.
        let modified_ok = (self.modified_before.is_none() && self.modified_since.is_none())
            || m.mtime.is_some_and(|t| {
                self.modified_before.is_none_or(|c| t < c)
                    && self.modified_since.is_none_or(|c| t >= c)
            });
        old_enough
            && modified_ok
            && self.min_size.is_none_or(|min| m.bytes >= min)
            && self.max_size.is_none_or(|max| m.bytes <= max)
    }
}

/// What a run did (or, in a dry run, would do).
#[derive(Debug, Default, Clone)]
pub struct Outcome {
    pub files: u64,
    pub dirs: u64,
    /// Disk usage of everything removed, hard links counted once; `None` when
    /// the run did not measure (see [`Options::measures`]).
    pub bytes: Option<u64>,
    /// Leaves kept because they did not match the filters.
    pub not_matched: u64,
    /// Entries kept because they matched `--exclude`.
    pub excluded: u64,
    /// Directories skipped because they are on another filesystem.
    pub other_fs: u64,
    pub error_count: u64,
    /// The first [`MAX_REPORTED_ERRORS`] error messages.
    pub errors: Vec<String>,
}

/// Rejects roots that are dangerous, missing, or overlapping, before any
/// deletion starts.
///
/// # Errors
/// - `/`, or a path whose last component is `.` or `..` (as `rm` refuses)
/// - a path that does not exist
/// - two roots that are the same, or one inside another: they would race each
///   other and double-count
pub fn validate_roots(roots: &[PathBuf]) -> anyhow::Result<()> {
    let mut resolved: Vec<(PathBuf, &PathBuf)> = Vec::with_capacity(roots.len());
    for root in roots {
        let raw = root.as_os_str().as_bytes();
        let trimmed = raw.strip_suffix(b"/").unwrap_or(raw);
        let last = trimmed.rsplit(|&b| b == b'/').next().unwrap_or(trimmed);
        if last == b"." || last == b".." {
            anyhow::bail!("refusing to remove '{}'", root.display());
        }
        let Some(name) = root.file_name() else {
            anyhow::bail!("refusing to remove '{}'", root.display());
        };
        fs::symlink_metadata(root)
            .map_err(|e| anyhow::anyhow!("cannot remove '{}': {}", root.display(), e))?;
        // Resolve the parent but not the root itself, which may be a symlink
        // (and then the link is what gets removed).
        let parent = parent_dir(root);
        let canonical = fs::canonicalize(parent)
            .map_err(|e| anyhow::anyhow!("cannot resolve '{}': {}", parent.display(), e))?
            .join(name);
        if canonical == Path::new("/") {
            anyhow::bail!("refusing to remove '/'");
        }
        resolved.push((canonical, root));
    }
    for (i, (a, a_root)) in resolved.iter().enumerate() {
        for (b, b_root) in &resolved[i + 1..] {
            if a == b {
                anyhow::bail!(
                    "'{}' and '{}' are the same path",
                    a_root.display(),
                    b_root.display()
                );
            }
            let (outer, inner) = if b.starts_with(a) {
                (a_root, b_root)
            } else if a.starts_with(b) {
                (b_root, a_root)
            } else {
                continue;
            };
            anyhow::bail!(
                "'{}' is inside '{}'; give only the outer path",
                inner.display(),
                outer.display()
            );
        }
    }
    Ok(())
}

/// Raises the soft open-file limit as far as the hard limit allows.
///
/// Each directory being worked on holds a descriptor, and with many workers
/// in a deep tree that can exceed a 256 (macOS) or 1024 (Linux) default. A
/// failure here only means `EMFILE` errors later, which are reported.
pub fn raise_fd_limit() {
    let mut lim = MaybeUninit::<libc::rlimit>::uninit();
    // SAFETY: getrlimit writes a full rlimit on success.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, lim.as_mut_ptr()) } != 0 {
        return;
    }
    // SAFETY: initialised by the successful call above.
    let mut lim = unsafe { lim.assume_init() };
    let hard = lim.rlim_max;
    // macOS rejects a soft limit above OPEN_MAX even when the hard limit is
    // "unlimited", so fall back to that.
    for target in [hard, hard.min(10_240)] {
        if lim.rlim_cur >= target {
            return;
        }
        lim.rlim_cur = target;
        // SAFETY: lim is a valid rlimit.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &lim) } == 0 {
            return;
        }
    }
}

/// Runs the removal over every root (in parallel, as well as within each).
///
/// Roots should have passed [`validate_roots`]. When `list` is given, every
/// path removed (or that would be) is written to it, one per line, in no
/// particular order.
pub fn run<'a>(
    roots: &[PathBuf],
    opts: &'a Options,
    list: Option<&'a mut (dyn Write + Send)>,
) -> Outcome {
    let progress = if opts.progress {
        let pb = ProgressBar::new_spinner();
        let verb = if opts.delete { "Removing" } else { "Measuring" };
        if let Ok(style) = ProgressStyle::default_spinner().template(&format!(
            "{{spinner}} {verb}… {{human_pos}} entries [{{elapsed}}]"
        )) {
            pb.set_style(style);
        }
        pb.enable_steady_tick(Duration::from_millis(100));
        pb
    } else {
        ProgressBar::hidden()
    };

    let ctx = Ctx {
        opts,
        files: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        not_matched: AtomicU64::new(0),
        excluded: AtomicU64::new(0),
        other_fs: AtomicU64::new(0),
        error_count: AtomicU64::new(0),
        errors: Mutex::new(Vec::new()),
        links: DashSet::new(),
        list: list.map(Mutex::new),
        progress,
    };

    roots.par_iter().for_each(|root| ctx.visit_root(root));
    ctx.progress.finish_and_clear();
    if let Some(list) = &ctx.list {
        let _ = lock(list).flush();
    }

    Outcome {
        files: ctx.files.into_inner(),
        dirs: ctx.dirs.into_inner(),
        bytes: opts.measures().then(|| ctx.bytes.into_inner()),
        not_matched: ctx.not_matched.into_inner(),
        excluded: ctx.excluded.into_inner(),
        other_fs: ctx.other_fs.into_inner(),
        error_count: ctx.error_count.into_inner(),
        errors: ctx.errors.into_inner().unwrap_or_else(|e| e.into_inner()),
    }
}

/// The end-of-run summary, for stderr.
pub fn render_summary(outcome: &Outcome, opts: &Options, elapsed: Duration) -> String {
    let mut s = String::new();
    let size = outcome
        .bytes
        .map(|b| format!(" ({})", humansize::format_size(b, humansize::DECIMAL)))
        .unwrap_or_default();
    let what = format!(
        "{} {} and {} {}{}",
        outcome.files,
        plural(outcome.files, "file", "files"),
        outcome.dirs,
        plural(outcome.dirs, "directory", "directories"),
        size
    );
    if opts.delete {
        let _ = writeln!(s, "Removed {} in {:.1?}", what, elapsed);
    } else {
        let _ = writeln!(
            s,
            "Dry run: nothing was deleted. Re-run with --yes to delete."
        );
        let _ = writeln!(s, "Would remove {}", what);
    }
    if outcome.not_matched > 0 {
        let _ = writeln!(
            s,
            "Kept {} {} not matching the filters",
            outcome.not_matched,
            plural(outcome.not_matched, "file", "files")
        );
    }
    if outcome.excluded > 0 {
        let _ = writeln!(
            s,
            "Kept {} {} matching --exclude",
            outcome.excluded,
            plural(outcome.excluded, "entry", "entries")
        );
    }
    if outcome.other_fs > 0 {
        let _ = writeln!(
            s,
            "Skipped {} {} on another filesystem",
            outcome.other_fs,
            plural(outcome.other_fs, "directory", "directories")
        );
    }
    for e in &outcome.errors {
        let _ = writeln!(s, "  {}", e);
    }
    let unlisted = outcome
        .error_count
        .saturating_sub(outcome.errors.len() as u64);
    if unlisted > 0 {
        let _ = writeln!(s, "  … and {} more errors", unlisted);
    }
    s
}

fn plural<'a>(n: u64, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// The directory to open to reach `root`: its parent, or `.` for a bare name.
fn parent_dir(root: &Path) -> &Path {
    match root.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

fn lock<T: ?Sized>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the directory entry says a child is, before any `stat`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dir,
    Leaf,
    /// `DT_UNKNOWN`: the filesystem does not fill `d_type`; `stat` to find out.
    Unknown,
}

struct Child {
    name: CString,
    kind: Kind,
}

/// The parts of an `lstat` this module uses.
struct Meta {
    dir: bool,
    dev: u64,
    ino: u64,
    nlink: u64,
    /// Disk usage, `st_blocks × 512`, as everywhere else in rudu.
    bytes: u64,
    atime: Option<u64>,
    mtime: Option<u64>,
}

impl Meta {
    // `st_dev` and `st_nlink` are u64 on Linux but i32/u16 on macOS, so these
    // casts are load-bearing on one platform and redundant on the other.
    #[allow(clippy::unnecessary_cast)]
    fn from_stat(st: &libc::stat) -> Self {
        Meta {
            dir: (st.st_mode & libc::S_IFMT) == libc::S_IFDIR,
            dev: st.st_dev as u64,
            ino: st.st_ino as u64,
            nlink: st.st_nlink as u64,
            bytes: (st.st_blocks as u64).saturating_mul(512),
            atime: u64::try_from(st.st_atime).ok(),
            mtime: u64::try_from(st.st_mtime).ok(),
        }
    }
}

fn stat_at(dir: BorrowedFd<'_>, name: &CStr) -> io::Result<Meta> {
    let mut st = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: name is NUL-terminated; fstatat fills st on success.
    let r = unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            st.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: initialised by the successful call above.
    let st = unsafe { st.assume_init() };
    Ok(Meta::from_stat(&st))
}

fn stat_fd(fd: BorrowedFd<'_>) -> io::Result<Meta> {
    let mut st = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat fills st on success.
    if unsafe { libc::fstat(fd.as_raw_fd(), st.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: initialised by the successful call above.
    let st = unsafe { st.assume_init() };
    Ok(Meta::from_stat(&st))
}

/// Opens directory `name` inside `parent` without following a symlink.
fn open_dir_at(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<OwnedFd> {
    // SAFETY: name is NUL-terminated; on success we own the returned fd.
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: fd is a fresh descriptor nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

fn unlink_at(parent: BorrowedFd<'_>, name: &CStr, dir: bool) -> io::Result<()> {
    let flags = if dir { libc::AT_REMOVEDIR } else { 0 };
    // SAFETY: name is NUL-terminated.
    if unsafe { libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), flags) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: always returns this thread's errno slot.
    unsafe { libc::__errno_location() }
}

#[cfg(not(target_os = "linux"))]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: always returns this thread's errno slot.
    unsafe { libc::__error() }
}

/// Reads every entry of an open directory (except `.` and `..`).
///
/// All names are collected before any is removed: whether `readdir` sees
/// entries unlinked during the listing is unspecified.
fn read_children(dir: BorrowedFd<'_>) -> io::Result<Vec<Child>> {
    // fdopendir takes ownership of its descriptor, and the caller still needs
    // `dir` for openat/unlinkat, so give it a duplicate.
    // SAFETY: plain descriptor duplication.
    let dup = unsafe { libc::fcntl(dir.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
    if dup < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: dup is a valid directory descriptor that we own.
    let dirp = unsafe { libc::fdopendir(dup) };
    if dirp.is_null() {
        let err = io::Error::last_os_error();
        // SAFETY: fdopendir failed, so dup is still ours to close.
        unsafe { libc::close(dup) };
        return Err(err);
    }

    let mut children = Vec::new();
    let result = loop {
        // readdir returns NULL for both end-of-directory and error; only
        // errno tells them apart.
        // SAFETY: errno_location points at this thread's errno.
        unsafe { *errno_location() = 0 };
        // SAFETY: dirp is a valid open DIR*.
        let ent = unsafe { libc::readdir(dirp) };
        if ent.is_null() {
            let err = io::Error::last_os_error();
            break match err.raw_os_error() {
                Some(0) | None => Ok(()),
                Some(_) => Err(err),
            };
        }
        // SAFETY: a non-null dirent from readdir is valid until the next call,
        // and d_name is NUL-terminated.
        let (name, d_type) = unsafe { (CStr::from_ptr((*ent).d_name.as_ptr()), (*ent).d_type) };
        let bytes = name.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let kind = match d_type {
            libc::DT_DIR => Kind::Dir,
            libc::DT_UNKNOWN => Kind::Unknown,
            _ => Kind::Leaf,
        };
        children.push(Child {
            name: name.to_owned(),
            kind,
        });
    };
    // SAFETY: dirp is valid; this also closes dup.
    unsafe { libc::closedir(dirp) };
    result.map(|()| children)
}

fn gone(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
}

/// Shared state of one run. Every counter is updated from many workers.
struct Ctx<'a> {
    opts: &'a Options,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    not_matched: AtomicU64,
    excluded: AtomicU64,
    other_fs: AtomicU64,
    error_count: AtomicU64,
    errors: Mutex<Vec<String>>,
    /// `(dev, ino)` of multi-link leaves already counted toward `bytes`.
    links: DashSet<(u64, u64)>,
    list: Option<Mutex<&'a mut (dyn Write + Send)>>,
    progress: ProgressBar,
}

impl Ctx<'_> {
    fn fail(&self, action: &str, path: &Path, err: impl Display) {
        self.error_count.fetch_add(1, Relaxed);
        let mut errors = lock(&self.errors);
        if errors.len() < MAX_REPORTED_ERRORS {
            errors.push(format!("cannot {} '{}': {}", action, path.display(), err));
        }
    }

    fn visit_root(&self, root: &Path) {
        let parent = match fs::File::open(parent_dir(root)) {
            Ok(f) => OwnedFd::from(f),
            Err(e) => return self.fail("open parent of", root, e),
        };
        let Some(name) = root.file_name() else {
            return self.fail("remove", root, "not a removable path");
        };
        let Ok(name) = CString::new(name.as_bytes()) else {
            return self.fail("remove", root, "name contains a NUL byte");
        };
        let root_dev = match stat_at(parent.as_fd(), &name) {
            Ok(m) => m.dev,
            Err(e) if gone(&e) => return,
            Err(e) => return self.fail("stat", root, e),
        };
        let child = Child {
            name,
            kind: Kind::Unknown,
        };
        self.visit(parent.as_fd(), &child, root, 0, root_dev);
    }

    /// Handles one entry of `parent`, whose full path is `path`.
    ///
    /// Returns whether the entry is gone afterwards (or, in a dry run, would
    /// be); a directory can only be removed once all its children are.
    fn visit(
        &self,
        parent: BorrowedFd<'_>,
        child: &Child,
        path: &Path,
        depth: usize,
        root_dev: u64,
    ) -> bool {
        self.progress.inc(1);
        if self.opts.exclude.is_match(path) {
            self.excluded.fetch_add(1, Relaxed);
            return false;
        }
        let meta =
            if child.kind == Kind::Unknown || (child.kind == Kind::Leaf && self.opts.measures()) {
                match stat_at(parent, &child.name) {
                    Ok(m) => Some(m),
                    Err(e) if gone(&e) => return true,
                    Err(e) => {
                        self.fail("stat", path, e);
                        return false;
                    }
                }
            } else {
                None
            };

        let is_dir = meta.as_ref().map_or(child.kind == Kind::Dir, |m| m.dir);
        if is_dir {
            return self.visit_dir(parent, &child.name, path, depth, root_dev);
        }
        // A filtered run always measures, so `meta` is present whenever a
        // filter has to be checked.
        if let Some(m) = &meta
            && !self.opts.selects(m)
        {
            self.not_matched.fetch_add(1, Relaxed);
            return false;
        }
        self.remove(parent, &child.name, path, meta.as_ref(), false)
    }

    fn visit_dir(
        &self,
        parent: BorrowedFd<'_>,
        name: &CStr,
        path: &Path,
        depth: usize,
        root_dev: u64,
    ) -> bool {
        let fd = match open_dir_at(parent, name) {
            Ok(fd) => fd,
            Err(e) if gone(&e) => return true,
            Err(e) => {
                self.fail("open directory", path, e);
                return false;
            }
        };
        // Stat the open descriptor, not the name: this is the directory we
        // will actually read, whatever the name points at by now.
        let meta = match stat_fd(fd.as_fd()) {
            Ok(m) => m,
            Err(e) => {
                self.fail("stat", path, e);
                return false;
            }
        };
        if meta.dev != root_dev {
            self.other_fs.fetch_add(1, Relaxed);
            return false;
        }
        if depth >= MAX_DEPTH {
            self.fail(
                "descend into",
                path,
                format!("more than {MAX_DEPTH} levels deep"),
            );
            return false;
        }
        let children = match read_children(fd.as_fd()) {
            Ok(c) => c,
            Err(e) => {
                self.fail("read directory", path, e);
                return false;
            }
        };

        // `count`, not `all`: `all` would stop at the first kept entry and
        // leave the rest of the directory unvisited.
        let kept = children
            .par_iter()
            .filter(|c| {
                let child_path = path.join(OsStr::from_bytes(c.name.to_bytes()));
                !self.visit(fd.as_fd(), c, &child_path, depth + 1, root_dev)
            })
            .count();
        drop(children);
        drop(fd);

        if kept > 0 {
            return false;
        }
        let remove_self = if self.opts.filtered() {
            self.opts.remove_empty_dirs && depth > 0
        } else {
            true
        };
        remove_self && self.remove(parent, name, path, Some(&meta), true)
    }

    fn remove(
        &self,
        parent: BorrowedFd<'_>,
        name: &CStr,
        path: &Path,
        meta: Option<&Meta>,
        dir: bool,
    ) -> bool {
        if self.opts.delete
            && let Err(e) = unlink_at(parent, name, dir)
        {
            // Removed by someone else meanwhile: gone, but not by us.
            if gone(&e) {
                return true;
            }
            let action = if dir { "remove directory" } else { "remove" };
            self.fail(action, path, e);
            return false;
        }
        if dir {
            self.dirs.fetch_add(1, Relaxed);
        } else {
            self.files.fetch_add(1, Relaxed);
        }
        if self.opts.measures()
            && let Some(m) = meta
            && (m.dir || m.nlink <= 1 || self.links.insert((m.dev, m.ino)))
        {
            self.bytes.fetch_add(m.bytes, Relaxed);
        }
        if let Some(list) = &self.list {
            // A closed pipe (`| head`) must not stop the run, so write errors
            // are ignored.
            let _ = writeln!(lock(list), "{}", path.display());
        }
        true
    }
}

#[cfg(test)]
mod tests;
