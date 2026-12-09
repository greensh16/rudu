//! Graceful interruption: Ctrl+C (`SIGINT`) or `SIGTERM` stops a scan early
//! and the results so far are still written.
//!
//! `SIGTERM` matters on HPC systems: when a batch job reaches its time limit,
//! SLURM sends `SIGTERM` and only sends `SIGKILL` after a grace period
//! (`KillWait`, 30 s by default), so a scan that runs out of walltime can still
//! leave its partial output behind.
//!
//! The handler only stores the signal number in an atomic — the one thing a
//! signal handler can safely do. The scan polls [`requested`] between entries,
//! stops walking, finishes the entries it has, and marks the result
//! interrupted: no cache is saved (the walk is incomplete) and the output is
//! flagged partial. A **second** signal exits immediately, with the
//! conventional status `128 + signal`, for when the user does not want to wait.

use std::sync::atomic::{AtomicI32, Ordering};

/// The first signal received, or 0.
static RECEIVED: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(sig: libc::c_int) {
    if RECEIVED
        .compare_exchange(0, sig, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        // Second signal: give up now. `_exit` is async-signal-safe; `exit`
        // (which runs destructors and flushes stdio) is not.
        unsafe { libc::_exit(128 + sig) };
    }
}

/// Installs the handler for `SIGINT` and `SIGTERM`.
///
/// A signal that was already *ignored* when rudu started stays ignored, as
/// shells expect: a non-interactive shell starts background jobs (`rudu … &`)
/// with `SIGINT` ignored, and `nohup`-style wrappers rely on the same rule.
///
/// Called by the scan paths of the binary only: `rudu rm` keeps the default
/// behaviour, since a deletion that stops half-way has nothing to "write".
pub fn install() {
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for sig in [libc::SIGINT, libc::SIGTERM] {
        unsafe {
            if libc::signal(sig, handler) == libc::SIG_IGN {
                libc::signal(sig, libc::SIG_IGN);
            }
        }
    }
}

/// Whether an interrupt has been received.
pub fn requested() -> bool {
    RECEIVED.load(Ordering::Relaxed) != 0
}

/// The signal received, if any.
pub fn signal() -> Option<i32> {
    match RECEIVED.load(Ordering::Relaxed) {
        0 => None,
        sig => Some(sig),
    }
}

/// The process exit status for an interrupted run: `128 + signal`, as a shell
/// reports a process killed by it (130 for Ctrl+C, 143 for `SIGTERM`).
pub fn exit_status() -> Option<i32> {
    signal().map(|sig| 128 + sig)
}

/// Marks the run interrupted as if `sig` had been received. For tests.
#[doc(hidden)]
pub fn simulate(sig: i32) {
    RECEIVED.store(sig, Ordering::SeqCst);
}

/// Clears the interrupt flag. For tests.
#[doc(hidden)]
pub fn reset() {
    RECEIVED.store(0, Ordering::SeqCst);
}
