//! The checks of one program, collected in one place.
//!
//! Each part posts its own checks and says how long they stay true. A part that stops posting turns to failed, so a
//! dead part can never keep showing its last good result.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use rmx_kernel::{Check, State};

struct Report {
    part: String,
    checks: Vec<Check>,
    posted: Instant,
    valid_for: Duration,
}

#[derive(Default)]
pub struct Board(Mutex<Vec<Report>>);

impl Board {
    /// Replaces the earlier checks of `part`.
    pub fn post(&self, part: &str, valid_for: Duration, checks: Vec<Check>) {
        let report = Report { part: part.to_string(), checks, posted: Instant::now(), valid_for };
        let mut reports = self.0.lock().expect("no panic while the board is locked");
        match reports.iter_mut().find(|r| r.part == part) {
            Some(old) => *old = report,
            None => reports.push(report),
        }
    }

    /// In the order in which the parts first reported.
    pub fn read(&self) -> Vec<Check> {
        self.read_at(Instant::now())
    }

    fn read_at(&self, now: Instant) -> Vec<Check> {
        let reports = self.0.lock().expect("no panic while the board is locked");
        let mut out = Vec::new();
        for r in reports.iter() {
            let age = now.saturating_duration_since(r.posted);
            if age <= r.valid_for {
                out.extend(r.checks.iter().cloned());
            } else {
                let detail = format!("no report for {} seconds", age.as_secs());
                out.push(Check::new(r.part.clone(), State::Failed, detail));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_goes_silent_fails() {
        let board = Board::default();
        board.post("feeds", Duration::from_secs(5), vec![Check::new("NSE cash", State::Ok, "live")]);
        board.post("feeds", Duration::from_secs(5), vec![Check::new("NSE cash", State::Ok, "still live")]);
        board.post("database", Duration::from_secs(60), vec![Check::new("database", State::Ok, "connected")]);
        assert_eq!(board.read()[0].detail, "still live");
        let later = board.read_at(Instant::now() + Duration::from_secs(20));
        assert_eq!((later[0].name.as_str(), later[0].state), ("feeds", State::Failed));
        assert_eq!(later[1].state, State::Ok);
    }
}
