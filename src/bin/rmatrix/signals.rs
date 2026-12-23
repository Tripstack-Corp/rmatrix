//! Being killed politely.
//!
//! A signal's default action ends the process on the spot, so none of the usual
//! teardown runs, and whoever gets the terminal next gets it raw, with no cursor
//! and the alternate screen on. Here a thread waits for the signals that ask a
//! program to stop, puts the terminal back, and then lets the signal do what it
//! would have done.
//!
//! The tempting design is a flag that the event loop checks, leaving by the same
//! door as `q`. It cannot be trusted to get there. When the terminal goes away,
//! which is what SIGHUP usually means, crossterm 0.29's read loop retries the end
//! of file forever inside `event::poll`. With SIGHUP not killing it, rmatrix was
//! still there four seconds after its window closed, having used 4.0 s of CPU.
//! The default action is all that ever prevented that, so whatever replaces it
//! must not depend on the loop.

use anyhow::{Context, Result};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;
use std::sync::mpsc::sync_channel;
use std::thread::Builder;
use std::time::Duration;

use crate::term::restore_for_good;

/// How long the terminal gets to take the restore sequence. The same second that
/// quitting allows. A terminal that has stopped reading (Ctrl-S, a suspended
/// tmux) blocks the write for as long as it likes, and `kill` has to work then
/// too.
const PATIENCE: Duration = Duration::from_secs(1);

/// From here on, SIGHUP, SIGINT and SIGTERM restore the terminal before they end
/// the process.
///
/// SIGINT is only ever sent from outside: in raw mode Ctrl-C is a key. SIGQUIT is
/// left alone, because whoever sends it wants a core dump of what was going on.
pub(crate) fn watch() -> Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM]).context("listening for signals")?;
    Builder::new()
        .name("rmatrix-signals".into())
        .spawn(move || {
            if let Some(signal) = signals.forever().next() {
                within(PATIENCE, restore_for_good);
                // Dying of the signal, rather than exiting with some status, is
                // what tells a shell or a supervisor that we were killed.
                let _ = emulate_default_handler(signal);
            }
        })
        .context("starting the signal thread")?;
    Ok(())
}

/// Run `work`, but wait no longer than `limit` for it. Returns whether it
/// finished. If not, it is left running on its own thread.
fn within(limit: Duration, work: impl FnOnce() + Send + 'static) -> bool {
    let (done, finished) = sync_channel(1);
    let spawned = Builder::new().spawn(move || {
        work();
        let _ = done.send(());
    });
    spawned.is_ok() && finished.recv_timeout(limit).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_terminal_that_never_takes_the_restore_does_not_stop_us_dying() {
        // Without the limit, `kill` would do nothing to an rmatrix whose
        // terminal is paused, which is worse than the mess it is there to
        // prevent.
        let started = Instant::now();
        assert!(!within(Duration::from_millis(50), || loop {
            std::thread::park();
        }));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_healthy_terminal_is_not_kept_waiting_for_the_limit() {
        let started = Instant::now();
        assert!(within(Duration::from_secs(60), || {}));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
