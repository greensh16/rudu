//! Live scan progress: counters a scan updates and anyone may read while it
//! runs.
//!
//! The scan publishes how many entries it has walked and how many it has
//! `lstat`ed, and which phase it is in. The spinner reads them to show live
//! counts instead of an opaque animation; in v2.0 they become the library's
//! progress events.
//!
//! Cost is kept out of the hot loops: the walk is single-threaded and stores
//! its count every [`PUBLISH_EVERY`] entries, and the parallel `lstat` phase
//! counts per worker in a [`Batch`] that flushes to the shared atomic only
//! every [`PUBLISH_EVERY`] entries, so threads never contend per entry.
//!
//! The counters are process-global, like the interrupt flag: one scan runs at
//! a time (`--report` scans its sources one after another), and [`start`]
//! resets them.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

/// How many entries are counted locally before being published.
pub const PUBLISH_EVERY: u64 = 1024;

static WALKED: AtomicU64 = AtomicU64::new(0);
static STATTED: AtomicU64 = AtomicU64::new(0);
static PHASE: AtomicU8 = AtomicU8::new(Phase::Idle as u8);

/// What the scan is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Idle = 0,
    /// Listing directories (the single-threaded walk).
    Walking = 1,
    /// Reading each entry's metadata (`lstat`), in parallel.
    Reading = 2,
    /// Summing directory totals and building the result.
    Aggregating = 3,
    Done = 4,
}

impl Phase {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Phase::Walking,
            2 => Phase::Reading,
            3 => Phase::Aggregating,
            4 => Phase::Done,
            _ => Phase::Idle,
        }
    }
}

/// A point-in-time reading of the counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub phase: Phase,
    /// Entries found by the walk so far (cache-hit subtrees are not walked
    /// and not counted).
    pub walked: u64,
    /// Entries whose metadata has been read so far.
    pub statted: u64,
}

/// Resets the counters at the start of a scan.
pub fn start() {
    WALKED.store(0, Relaxed);
    STATTED.store(0, Relaxed);
    set_phase(Phase::Walking);
}

pub fn set_phase(phase: Phase) {
    PHASE.store(phase as u8, Relaxed);
}

/// Publishes the walk's running total (called by the walk loop, which counts
/// locally).
pub fn set_walked(n: u64) {
    WALKED.store(n, Relaxed);
}

/// Reads the counters.
pub fn snapshot() -> Snapshot {
    Snapshot {
        phase: Phase::from_u8(PHASE.load(Relaxed)),
        walked: WALKED.load(Relaxed),
        statted: STATTED.load(Relaxed),
    }
}

/// A per-worker count of `lstat`ed entries, added to the shared counter every
/// [`PUBLISH_EVERY`] entries and when dropped.
#[derive(Debug, Default)]
pub struct Batch(u64);

impl Batch {
    pub fn tick(&mut self) {
        self.0 += 1;
        if self.0 == PUBLISH_EVERY {
            STATTED.fetch_add(self.0, Relaxed);
            self.0 = 0;
        }
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        if self.0 > 0 {
            STATTED.fetch_add(self.0, Relaxed);
        }
    }
}

/// The spinner's message for a snapshot, e.g.
/// `reading metadata: 120,000 of 1,250,000 entries`.
pub fn describe(s: Snapshot) -> String {
    match s.phase {
        Phase::Idle | Phase::Walking => format!("listing directories: {} entries", group(s.walked)),
        Phase::Reading => format!(
            "reading metadata: {} of {} entries",
            group(s.statted),
            group(s.walked)
        ),
        Phase::Aggregating | Phase::Done => {
            format!("summing totals: {} entries", group(s.walked))
        }
    }
}

/// A count with thousands separators, as the spinner shows it.
pub fn describe_count(n: u64) -> String {
    group(n)
}

/// `1234567` → `1,234,567`.
fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Keeps a spinner's message in step with the counters until dropped.
///
/// A background thread refreshes the message every 200 ms; the scan's own
/// threads never touch the progress bar.
pub struct Ticker {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Ticker {
    pub fn start(pb: indicatif::ProgressBar) -> Self {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        pb.set_message(describe(snapshot()));
        let handle = std::thread::Builder::new()
            .name("rudu-progress".into())
            .spawn(move || {
                while !flag.load(Relaxed) {
                    pb.set_message(describe(snapshot()));
                    std::thread::park_timeout(std::time::Duration::from_millis(200));
                }
            })
            .ok();
        Ticker { stop, handle }
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(h) = self.handle.take() {
            h.thread().unpark();
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1000), "1,000");
        assert_eq!(group(1_234_567), "1,234,567");
    }

    #[test]
    fn describes_each_phase() {
        let s = |phase, walked, statted| Snapshot {
            phase,
            walked,
            statted,
        };
        assert_eq!(
            describe(s(Phase::Walking, 12_000, 0)),
            "listing directories: 12,000 entries"
        );
        assert_eq!(
            describe(s(Phase::Reading, 12_000, 3_000)),
            "reading metadata: 3,000 of 12,000 entries"
        );
    }

    #[test]
    fn batch_flushes_every_publish_interval() {
        // Only the local remainder is checked: other lib tests scan
        // concurrently and reset the shared counters.
        let mut b = Batch::default();
        for _ in 0..PUBLISH_EVERY + 5 {
            b.tick();
        }
        assert_eq!(b.0, 5);
    }
}
