//! Saves today's prices every few seconds, so that they are there again after a restart.

use std::io;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use kernel::{Check, State, ist};

use crate::application::market::Kept;
use crate::application::ports::PriceStore;
use crate::application::receiving::CurrentMarket;

const EVERY: Duration = Duration::from_secs(10);
/// A disk that hangs blocks the writing instead of failing.
const HANGS_AFTER: Duration = Duration::from_secs(60);

/// Saves on a thread of its own until it is dropped, and once more then.
pub struct Saving {
    last: Arc<Mutex<Attempt>>,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

struct Attempt {
    at: Instant,
    /// `None` as long as no day is loaded.
    result: Option<Result<Timestamp, String>>,
}

/// What was saved before the last restart. Without it the program starts all the same.
pub fn last_save(store: &dyn PriceStore) -> Option<Kept> {
    store.load().unwrap_or_else(|e| {
        tracing::warn!(event = "prices.not_restored", "today's prices from before the restart cannot be read: {e}");
        None
    })
}

impl Saving {
    pub fn start(store: Arc<dyn PriceStore>, market: CurrentMarket) -> io::Result<Self> {
        Self::every(EVERY, store, market)
    }

    fn every(pause: Duration, store: Arc<dyn PriceStore>, market: CurrentMarket) -> io::Result<Self> {
        let last = Arc::new(Mutex::new(Attempt { at: Instant::now(), result: None }));
        let (stop, stopped) = mpsc::channel();
        let shown = Arc::clone(&last);
        let thread = thread::Builder::new().name("save-prices".into()).spawn(move || {
            let mut saved = None;
            loop {
                let is_last = stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout);
                let newest = market.borrow().clone();
                let result = newest.map(|market| save(&*store, market.keep(), &mut saved));
                *shown.lock().unwrap_or_else(PoisonError::into_inner) = Attempt { at: Instant::now(), result };
                if is_last {
                    return;
                }
            }
        })?;
        Ok(Self { last, stop: Some(stop), thread: Some(thread) })
    }

    pub fn check(&self) -> Check {
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        judge(last.at.elapsed(), last.result.as_ref())
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Prices that have not changed are not written again: outside trading hours the disk has nothing to do.
fn save(store: &dyn PriceStore, kept: Kept, saved: &mut Option<Kept>) -> Result<Timestamp, String> {
    if saved.as_ref() != Some(&kept) {
        store.save(&kept).map_err(|e| {
            *saved = None;
            e.to_string()
        })?;
        *saved = Some(kept);
    }
    Ok(Timestamp::now())
}

/// Never a failure as long as it answers: everything goes on, and only a restart would lose something.
fn judge(age: Duration, result: Option<&Result<Timestamp, String>>) -> Check {
    const NAME: &str = "Saved prices";
    match result {
        _ if age > HANGS_AFTER => {
            Check::new(NAME, State::Failed, format!("the disk does not answer for {} seconds", age.as_secs()))
        }
        None => Check::new(NAME, State::Waiting, "no day is loaded yet"),
        Some(Ok(at)) => Check::new(NAME, State::Ok, format!("as of {}", ist::from_utc(*at).strftime("%H:%M:%S"))),
        Some(Err(problem)) => Check::new(
            NAME,
            State::Warning,
            format!("cannot be saved, a restart would lose the prices of today: {problem}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::sync::watch;

    use super::*;
    use crate::application::market::tests::market_with_prices;

    #[derive(Default)]
    struct Disk {
        saves: Mutex<Vec<Kept>>,
        fails: AtomicU32,
    }

    impl PriceStore for Disk {
        fn save(&self, kept: &Kept) -> io::Result<()> {
            if self.fails.load(Ordering::Relaxed) > 0 {
                self.fails.fetch_sub(1, Ordering::Relaxed);
                return Err(io::Error::other("the disk is full"));
            }
            self.saves.lock().unwrap().push(kept.clone());
            Ok(())
        }

        fn load(&self) -> io::Result<Option<Kept>> {
            Err(io::Error::other("it is damaged"))
        }
    }

    #[test]
    fn prices_are_saved_at_the_end_too_and_only_when_they_changed() {
        let disk = Arc::new(Disk::default());
        let (give, market) = watch::channel(None);
        let saving = Saving::every(Duration::from_millis(2), Arc::clone(&disk) as _, market).unwrap();
        assert_eq!(saving.check().state, State::Waiting);
        let newest = Arc::new(market_with_prices());
        give.send_replace(Some(Arc::clone(&newest)));
        while saving.check().state != State::Ok {
            thread::sleep(Duration::from_millis(1));
        }
        thread::sleep(Duration::from_millis(20));
        drop(saving);
        assert_eq!(*disk.saves.lock().unwrap(), [newest.keep()]);

        let saving = Saving::start(Arc::clone(&disk) as _, give.subscribe()).unwrap();
        drop(saving);
        assert_eq!(disk.saves.lock().unwrap().len(), 2, "without waiting for the next time");
    }

    #[test]
    fn a_save_that_fails_is_shown_and_tried_again() {
        let disk = Disk { fails: AtomicU32::new(1), ..Disk::default() };
        let kept = market_with_prices().keep();
        let mut saved = Some(kept.clone());
        assert!(save(&disk, Kept::default(), &mut saved).is_err());
        assert!(save(&disk, kept.clone(), &mut saved).is_ok());
        assert_eq!(*disk.saves.lock().unwrap(), [kept], "although it was the last one that worked");
        assert!(last_save(&disk).is_none());

        let second = Duration::from_secs(1);
        let full = Err("the disk is full".to_string());
        assert_eq!(judge(second, Some(&full)).state, State::Warning);
        assert_eq!(judge(HANGS_AFTER + second, Some(&Ok(Timestamp::now()))).state, State::Failed);
    }
}
