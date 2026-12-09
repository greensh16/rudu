//! The cgroup memory limit this process runs under, for
//! `--memory-limit auto`.
//!
//! Slurm (and PBS with cgroups, and container runtimes) enforce a job's memory
//! request with a cgroup: a job that goes past it is killed by the kernel, so
//! the limit is the number rudu has to stay under, not the machine's RAM.
//!
//! Both cgroup versions are read. The process's own cgroup is often not the
//! one carrying the limit — Slurm puts each task in a child of the job's
//! cgroup, and the child says `max` — so every ancestor up to the mount point
//! is checked and the smallest limit wins.
//!
//! Linux only; elsewhere there is no limit to find.

use std::path::{Path, PathBuf};

/// A memory limit and the file it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub bytes: u64,
    pub source: PathBuf,
}

/// cgroup v1 reports "no limit" as a huge number (`PAGE_COUNTER_MAX` pages,
/// about 2^63 bytes); anything at least this large is treated as none.
const V1_UNLIMITED: u64 = 1 << 60;

/// The share of the cgroup limit `--memory-limit auto` uses, in percent: the
/// rest is headroom for what the RSS check cannot see (page cache charged to
/// the job, allocator slack between checks).
pub const AUTO_PERCENT: u64 = 90;

/// The memory limit of this process's cgroup, if it has one.
pub fn memory_limit() -> Option<Limit> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let own = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    limit_from(&own, Path::new("/sys/fs/cgroup"))
}

/// The limit for a process whose `/proc/self/cgroup` reads `own`, with the
/// cgroup filesystem mounted at `mount`.
///
/// On a hybrid system the memory controller lives in the v1 hierarchy, so v1
/// is tried first; a pure v2 system has no `memory` line.
pub fn limit_from(own: &str, mount: &Path) -> Option<Limit> {
    let mut v2 = None;
    for line in own.lines() {
        let mut parts = line.splitn(3, ':');
        let (Some(id), Some(controllers), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if id == "0" && controllers.is_empty() {
            v2 = Some(path);
        } else if controllers.split(',').any(|c| c == "memory")
            && let Some(limit) =
                smallest_on_path(&mount.join("memory"), path, "memory.limit_in_bytes")
        {
            return Some(limit);
        }
    }
    smallest_on_path(mount, v2?, "memory.max")
}

/// The smallest limit in `file` at `base/path` and each of its ancestors up
/// to and including `base`.
fn smallest_on_path(base: &Path, path: &str, file: &str) -> Option<Limit> {
    let mut dir = base.join(path.trim_start_matches('/'));
    let mut best: Option<Limit> = None;
    loop {
        let candidate = dir.join(file);
        if let Some(bytes) = std::fs::read_to_string(&candidate)
            .ok()
            .and_then(|s| parse_limit(&s))
            && best.as_ref().is_none_or(|b| bytes < b.bytes)
        {
            best = Some(Limit {
                bytes,
                source: candidate,
            });
        }
        if dir == base || !dir.pop() || !dir.starts_with(base) {
            break;
        }
    }
    best
}

/// A limit file's contents: bytes, or `None` for `max` and v1's "unlimited".
fn parse_limit(text: &str) -> Option<u64> {
    let bytes: u64 = text.trim().parse().ok()?;
    (bytes > 0 && bytes < V1_UNLIMITED).then_some(bytes)
}

/// The `--memory-limit auto` value in MB (MiB, as the flag counts them) for
/// a cgroup limit of `bytes`.
pub fn auto_limit_mb(bytes: u64) -> u64 {
    (bytes / 100 * AUTO_PERCENT / (1024 * 1024)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn v2_takes_the_smallest_limit_on_the_path() {
        // Slurm: the job cgroup is limited, the task cgroup beneath it is not.
        let tmp = tempfile::TempDir::new().unwrap();
        let m = tmp.path();
        write(
            m,
            "system.slice/slurmstepd.scope/job_1/memory.max",
            "8589934592\n",
        );
        write(
            m,
            "system.slice/slurmstepd.scope/job_1/step_0/memory.max",
            "max\n",
        );
        write(
            m,
            "system.slice/slurmstepd.scope/job_1/step_0/task_0/memory.max",
            "max\n",
        );
        let own = "0::/system.slice/slurmstepd.scope/job_1/step_0/task_0\n";
        let limit = limit_from(own, m).unwrap();
        assert_eq!(limit.bytes, 8 << 30);
        assert!(limit.source.ends_with("job_1/memory.max"));
    }

    #[test]
    fn v2_container_limit_at_the_mount_root() {
        // A container with its own cgroup namespace sees itself at `/`.
        let tmp = tempfile::TempDir::new().unwrap();
        write(tmp.path(), "memory.max", "1073741824");
        assert_eq!(limit_from("0::/\n", tmp.path()).unwrap().bytes, 1 << 30);
    }

    #[test]
    fn v1_memory_controller_and_unlimited() {
        let tmp = tempfile::TempDir::new().unwrap();
        let m = tmp.path();
        write(
            m,
            "memory/slurm/uid_1/job_2/memory.limit_in_bytes",
            "4294967296",
        );
        write(
            m,
            "memory/slurm/memory.limit_in_bytes",
            "9223372036854771712",
        );
        let own = "12:pids:/slurm/uid_1/job_2\n5:memory:/slurm/uid_1/job_2/step_0\n";
        assert_eq!(limit_from(own, m).unwrap().bytes, 4 << 30);

        // Only the "unlimited" sentinel: no limit.
        let own = "5:memory,hugetlb:/slurm\n";
        assert_eq!(limit_from(own, m), None);
    }

    #[test]
    fn no_limit_anywhere() {
        let tmp = tempfile::TempDir::new().unwrap();
        write(tmp.path(), "user.slice/memory.max", "max");
        assert_eq!(limit_from("0::/user.slice\n", tmp.path()), None);
        assert_eq!(limit_from("", tmp.path()), None);
    }

    #[test]
    fn auto_uses_ninety_percent_in_mib() {
        assert_eq!(auto_limit_mb(8 << 30), 7372);
        assert_eq!(auto_limit_mb(1), 1);
    }
}
