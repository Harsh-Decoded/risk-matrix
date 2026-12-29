//! One trading day that has ended: whether its files have to be loaded, and for how long the days after it wait for that.

use jiff::Timestamp;

use super::plan::{Settling, TRY_AGAIN_AFTER, is_over};

/// So often the same files are tried before the days after it are loaded, which ends the chance of a missed day.
const TRIES: u32 = 2;

/// `T` is what tells whether anything in its folder has changed.
#[derive(Debug)]
pub struct EarlierDay<T> {
    files: Settling<T>,
    /// What it was loaded from the last time.
    loaded_from: Option<T>,
    /// Since the last time that it went well.
    failed: Option<Failed<T>>,
}

#[derive(Debug)]
struct Failed<T> {
    times: u32,
    last: Timestamp,
    /// `None` when its folder could not be looked at.
    files: Option<T>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next<T> {
    /// Everything in its folder is loaded.
    Nothing,
    /// Its files are still changing, or it has failed a moment ago.
    Wait,
    Load(T),
}

impl<T> Default for EarlierDay<T> {
    fn default() -> Self {
        Self { files: Settling::default(), loaded_from: None, failed: None }
    }
}

impl<T: PartialEq + Clone> EarlierDay<T> {
    /// What there is to do. `found` is `None` when the folder cannot be looked at, which counts as a try that has failed.
    pub fn look(&mut self, now: Timestamp, found: Option<T>) -> Next<T> {
        let Some(found) = found else {
            if !self.has_just_failed(now) {
                self.failed(now, None);
            }
            return Next::Wait;
        };
        let is_settled = self.files.look(now, found.clone()).is_some();
        if self.loaded_from.as_ref() == Some(&found) {
            self.failed = None;
            return Next::Nothing;
        }
        // somebody has corrected them, so they get tries of their own
        if self.failed.as_ref().is_some_and(|failed| failed.files.as_ref() != Some(&found)) {
            self.failed = None;
        }
        if is_settled && !self.has_just_failed(now) { Next::Load(found) } else { Next::Wait }
    }

    pub fn loaded(&mut self, files: T) {
        (self.loaded_from, self.failed) = (Some(files), None);
    }

    pub fn failed(&mut self, now: Timestamp, files: Option<T>) {
        let times = self.failed.as_ref().map_or(0, |failed| failed.times) + 1;
        self.failed = Some(Failed { times, last: now, files });
    }

    /// Whether there is still a point in waiting for it.
    pub fn has_tries_left(&self) -> bool {
        self.failed.as_ref().is_none_or(|failed| failed.times < TRIES)
    }

    fn has_just_failed(&self, now: Timestamp) -> bool {
        self.failed.as_ref().is_some_and(|failed| !is_over(failed.last, TRY_AGAIN_AFTER, now))
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use jiff::civil::date;
    use kernel::ist;

    use super::*;

    fn at(second: i64) -> Timestamp {
        ist::at(date(2026, 12, 29), 8, 0) + SignedDuration::from_secs(second)
    }

    #[test]
    fn r4_a_day_is_loaded_once_from_the_same_files() {
        let mut day = EarlierDay::default();
        assert_eq!(day.look(at(0), Some("a")), Next::Wait, "somebody may still be copying");
        assert_eq!(day.look(at(10), Some("a")), Next::Load("a"));
        day.loaded("a");
        assert_eq!(day.look(at(15), Some("a")), Next::Nothing);
        assert_eq!(day.look(at(20), Some("b")), Next::Wait);
        assert_eq!(day.look(at(30), Some("b")), Next::Load("b"));
    }

    #[test]
    fn r4_the_same_files_are_tried_twice_before_the_later_days_go_on_and_then_again() {
        let mut day = EarlierDay::default();
        day.look(at(0), Some("a"));
        day.failed(at(10), Some("a"));
        assert_eq!((day.look(at(69), Some("a")), day.has_tries_left()), (Next::Wait, true));
        assert_eq!(day.look(at(70), Some("a")), Next::Load("a"));
        day.failed(at(70), Some("a"));
        assert!(!day.has_tries_left());
        assert_eq!(day.look(at(130), Some("a")), Next::Load("a"), "nothing else tells that a fault is over");
    }

    #[test]
    fn r4_corrected_files_get_tries_of_their_own() {
        let mut day = EarlierDay::default();
        for second in [10, 70] {
            day.failed(at(second), Some("a"));
        }
        assert_eq!((day.look(at(75), Some("b")), day.has_tries_left()), (Next::Wait, true));
        assert_eq!(day.look(at(85), Some("b")), Next::Load("b"), "without the wait after a fault");
    }

    #[test]
    fn r4_a_clock_that_was_ahead_makes_nobody_wait_until_it_is_that_late() {
        let mut day = EarlierDay::default();
        day.look(at(20_000), Some("a"));
        assert_eq!(day.look(at(0), Some("a")), Next::Wait);
        assert_eq!(day.look(at(10), Some("a")), Next::Load("a"));
        day.failed(at(20_000), Some("a"));
        assert_eq!(day.look(at(15), Some("a")), Next::Load("a"));
    }

    #[test]
    fn r4_a_folder_that_cannot_be_looked_at_has_two_tries_too() {
        let mut day = EarlierDay::<&str>::default();
        for second in [0, 5, 59] {
            assert_eq!((day.look(at(second), None), day.has_tries_left()), (Next::Wait, true), "{second}");
        }
        day.look(at(60), None);
        assert!(!day.has_tries_left());
        day.look(at(65), Some("a"));
        assert!(day.has_tries_left());
    }
}
