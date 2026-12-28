//! Docker restarts a program that ends, but not one that hangs. So a program ends itself when its main loop stops.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Held by the loop that is watched. Dropping it ends the watch.
pub struct Heartbeat {
    started: Instant,
    last_beat_ms: Arc<AtomicU64>,
}

impl Heartbeat {
    pub fn beat(&self) {
        self.last_beat_ms.store(self.started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
}

pub fn watch(limit: Duration, on_stuck: impl FnOnce(Duration) + Send + 'static) -> Heartbeat {
    let started = Instant::now();
    let last_beat_ms = Arc::new(AtomicU64::new(0));
    let seen = Arc::downgrade(&last_beat_ms);
    thread::Builder::new()
        .name("watchdog".into())
        .spawn(move || {
            loop {
                thread::sleep(limit / 10);
                let Some(last) = seen.upgrade() else { return };
                let silent = started.elapsed().saturating_sub(Duration::from_millis(last.load(Ordering::Relaxed)));
                if silent > limit {
                    return on_stuck(silent);
                }
            }
        })
        .expect("the watchdog thread starts");
    Heartbeat { started, last_beat_ms }
}

/// End the process without waiting for anything, because whatever hangs may hold a lock the normal way out needs.
pub fn end_process(silent: Duration) {
    thread::spawn(move || {
        tracing::error!(
            event = "program.hangs",
            silent_secs = silent.as_secs(),
            "the main loop hangs, ending the program"
        )
    });
    thread::sleep(Duration::from_millis(500));
    std::process::abort();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_loop_that_stops_is_noticed_and_one_that_beats_is_not() {
        let (tx, rx) = mpsc::channel();
        let heart = watch(Duration::from_millis(200), move |silent| tx.send(silent).unwrap());
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(20));
            heart.beat();
        }
        assert!(rx.try_recv().is_err(), "ended although the loop was moving");
        assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap() > Duration::from_millis(200));
    }

    #[test]
    fn a_loop_that_ended_on_purpose_is_not_watched() {
        let (tx, rx) = mpsc::channel();
        drop(watch(Duration::from_millis(50), move |silent| tx.send(silent).unwrap()));
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    }
}
