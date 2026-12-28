//! How often somebody may try to sign in.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;

use jiff::{SignedDuration, Timestamp};

const WRONG_IN_A_ROW: i32 = 5;
pub const LOCKED_FOR: SignedDuration = SignedDuration::from_mins(15);

/// The count after one more wrong password, and until when the user is locked if that was one too many. The count then
/// starts again.
pub fn after_wrong_password(wrong_before: i32, now: Timestamp) -> (i32, Option<Timestamp>) {
    match wrong_before + 1 {
        WRONG_IN_A_ROW.. => (0, Some(now + LOCKED_FOR)),
        count => (count, None),
    }
}

pub fn is_locked(until: Option<Timestamp>, now: Timestamp) -> bool {
    until.is_some_and(|until| now < until)
}

const TRIES: usize = 20;
const WITHIN: SignedDuration = SignedDuration::from_mins(1);

/// Tries of each address in the last minute.
#[derive(Default)]
pub struct Tries {
    of: HashMap<IpAddr, VecDeque<Timestamp>>,
}

impl Tries {
    /// Counts one try, or refuses it.
    pub fn one_more(&mut self, address: IpAddr, now: Timestamp) -> bool {
        let is_old = |at: &Timestamp| now.duration_since(*at) >= WITHIN;
        // the list of addresses would grow for ever otherwise
        self.of.retain(|_, tries| tries.back().is_some_and(|last| !is_old(last)));
        let tries = self.of.entry(address).or_default();
        while tries.front().is_some_and(is_old) {
            tries.pop_front();
        }
        let is_allowed = tries.len() < TRIES;
        if is_allowed {
            tries.push_back(now);
        }
        is_allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: Timestamp = Timestamp::UNIX_EPOCH;

    fn later(seconds: i64) -> Timestamp {
        NOON + SignedDuration::from_secs(seconds)
    }

    #[test]
    fn s3_the_fifth_wrong_password_locks_for_a_quarter_of_an_hour() {
        let mut wrong = 0;
        for _ in 0..4 {
            let (count, until) = after_wrong_password(wrong, NOON);
            assert_eq!(until, None);
            wrong = count;
        }
        let (count, until) = after_wrong_password(wrong, NOON);
        assert_eq!((count, until), (0, Some(later(900))));
        assert!(is_locked(until, later(899)) && !is_locked(until, later(900)));
    }

    #[test]
    fn s5_one_address_tries_twenty_times_a_minute() {
        let mut tries = Tries::default();
        let (one, other) = (IpAddr::from([192, 0, 2, 1]), IpAddr::from([192, 0, 2, 2]));
        assert!((0..20).all(|second| tries.one_more(one, later(second))));
        assert!(!tries.one_more(one, later(30)), "the twenty-first");
        assert!(tries.one_more(other, later(30)), "another address");
        assert!(tries.one_more(one, later(60)), "the first one is a minute old");
        assert!(!tries.one_more(one, later(60)));
    }

    #[test]
    fn addresses_that_stopped_trying_are_forgotten() {
        let mut tries = Tries::default();
        tries.one_more(IpAddr::from([192, 0, 2, 1]), NOON);
        tries.one_more(IpAddr::from([192, 0, 2, 2]), later(61));
        assert_eq!(tries.of.len(), 1);
    }
}
