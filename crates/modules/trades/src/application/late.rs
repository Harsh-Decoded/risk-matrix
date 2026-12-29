//! Looks at the files of days that have ended once more: an order system can correct a trade afterwards, and the program
//! can have stood still while the last trades came.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::io;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use reference::{Finder, in_words};

use crate::adapters::file::{self, Look};
use crate::application::follower::{Follower, Problem, Reading};
use crate::domain::source::Source;

/// More than the days that anybody asks for.
const DAYS_KEPT: usize = 7;

/// What became of a day so far.
struct Ended {
    reading: Reading,
    /// The version of the reference data in which the day had no contracts.
    no_contracts_in: Option<i64>,
    /// Whether it is noted that the file could be read.
    is_noted: bool,
}

/// For one source with a date in its file's name.
pub struct LateReader {
    follower: Follower,
    days: BTreeMap<Date, Ended>,
}

impl LateReader {
    /// `None` when every day's file has the same name, because an earlier one is gone.
    pub fn new(follower: Follower) -> Option<Self> {
        follower.source.is_dated().then(|| Self { follower, days: BTreeMap::new() })
    }

    pub fn source(&self) -> &Source {
        &self.follower.source
    }

    /// The days to look at, when `newest` has the one whose file is followed now.
    pub fn days(&self, newest: &Finder) -> Vec<Date> {
        let (segment, day) = (self.source().segment, newest.day());
        day.days.get(&segment).map_or(vec![], |of| day.calendar.still_corrected(segment, of.date))
    }

    /// Reads what is new in the file of `day`, and says whether anything was. `version` is that of the newest reference
    /// data, with which lines that wait for their contract are tried again. `contracts` reads those of the day, and is
    /// asked only when they are needed.
    ///
    /// Settings that have changed since do not count for a file that stays as it was: they can be made for the way in
    /// which the order system writes from now on.
    pub async fn read<E: Display>(
        &mut self,
        day: Date,
        version: i64,
        contracts: impl AsyncFnOnce() -> Result<Arc<Finder>, E>,
        now: Timestamp,
    ) -> Result<bool, String> {
        let result = self.look(day, version, contracts, now).await;
        if result.is_err() {
            // what the database has now decides where reading goes on
            self.days.remove(&day);
        }
        while self.days.len() > DAYS_KEPT {
            self.days.pop_first();
        }
        result.map_err(|problem| format!("{} of {}: {problem}", self.source().name, in_words(day)))
    }

    async fn look<E: Display>(
        &mut self,
        day: Date,
        version: i64,
        contracts: impl AsyncFnOnce() -> Result<Arc<Finder>, E>,
        now: Timestamp,
    ) -> Result<bool, Problem> {
        if !self.days.contains_key(&day) {
            let reading = self.follower.open(day).await?;
            self.days.insert(day, Ended { reading, no_contracts_in: None, is_noted: false });
        }
        let Self { follower, days } = self;
        let ended = days.get_mut(&day).expect("it was just put there");
        let r = &mut ended.reading;
        let place = r.stored.as_ref().map(|s| s.place.clone()).unwrap_or_default();
        let path = follower.path_of(r);
        let failed = |error| Problem::File { name: r.file_name.clone(), error };
        let is_new = match file::on_a_thread(move || file::look(&path, &place, None)).await {
            Ok(Look::New { part: None, .. }) => false,
            Ok(Look::WrittenAgain { size: 0 }) => {
                return Err(failed(io::Error::other("it is empty now, and the trades that were read from it stay")));
            }
            Ok(_) => true,
            // an order system may put its old files away, and what was missing on the day itself is known
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(failed(error)),
        };
        let waits = r.counts.waiting > 0 && r.tried_with != Some(version);
        let mut has_read = false;
        if is_new || waits {
            if ended.no_contracts_in == Some(version) {
                return Ok(false);
            }
            let contracts = contracts().await.map_err(|e| Problem::Contracts(e.to_string()))?;
            let of_day = contracts.day().days.get(&follower.source.segment);
            if of_day.is_none_or(|of| of.date != day) {
                ended.no_contracts_in = Some(version);
                return Ok(false);
            }
            let before = (r.stored.as_ref().map(|s| s.place.clone()), r.counts.waiting);
            while follower.read_on(r, &contracts, now).await?.more {}
            has_read = before != (r.stored.as_ref().map(|s| s.place.clone()), r.counts.waiting);
        }
        if !ended.is_noted {
            follower.note(day, None).await?;
            ended.is_noted = true;
        }
        Ok(has_read)
    }
}
