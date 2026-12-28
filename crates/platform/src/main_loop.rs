//! The main loop of a program that does its live work on one thread.
//!
//! Whatever goes wrong with it ends the program, so that Docker starts it again: a panic through the error returned
//! here, a hang through the watchdog.

use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use tokio::sync::oneshot;

use crate::stop::Stop;
use crate::watchdog;

/// Calls `step` every `cycle` until the stop signal, on a thread of its own.
pub async fn run(
    cycle: Duration,
    hangs_after: Duration,
    stop: Stop,
    mut step: impl FnMut() + Send + 'static,
) -> Result<()> {
    let (tell_end, ended) = oneshot::channel::<()>();
    let thread = thread::Builder::new().name("main-loop".into()).spawn(move || {
        // dropped when the thread ends, also by a panic
        let _tell_end = tell_end;
        let heart = watchdog::watch(hangs_after, watchdog::end_process);
        while !stop.requested() {
            step();
            heart.beat();
            thread::sleep(cycle);
        }
    })?;
    let _ = ended.await;
    tokio::task::spawn_blocking(move || thread.join()).await?.map_err(|_| anyhow!("the main loop crashed"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stop;

    const CYCLE: Duration = Duration::from_millis(5);
    const HANGS_AFTER: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn a_crash_ends_it_with_an_error() {
        let (_stopper, stop) = stop::channel();
        let mut steps = 0;
        let crashes = move || {
            steps += 1;
            assert!(steps < 3, "a bug");
        };
        assert!(run(CYCLE, HANGS_AFTER, stop, crashes).await.is_err());
    }

    #[tokio::test]
    async fn the_stop_signal_ends_it_well() {
        let (stopper, stop) = stop::channel();
        assert!(run(CYCLE, HANGS_AFTER, stop, move || stopper.stop()).await.is_ok());
    }
}
