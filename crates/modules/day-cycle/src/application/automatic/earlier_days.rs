//! The trading days that have ended. Their files can still be corrected, and one that was missed is made up for.

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use reference::{Calendar, in_words};
use sqlx::PgConnection;

use super::Automatic;
use crate::adapters::runs;
use crate::domain::earlier_day::Next;
use crate::domain::run::Job;

/// What became of a look at them.
#[derive(Debug, Default)]
pub(super) struct Seen {
    /// The missed day for which the later ones have to wait.
    pub(super) comes_first: Option<Date>,
    /// The folders that cannot be looked at.
    pub(super) problems: Vec<String>,
}

impl Automatic {
    /// Loads those of `days` whose files have changed or were never loaded, the earlier first. When only a standing list
    /// has changed, every day stays as it is.
    ///
    /// A day was missed when one of its segments has neither its contracts nor those of a later day. It can still get
    /// them, and not any more once a later day has its own.
    pub(super) async fn load_earlier_days(
        &mut self,
        db: &mut PgConnection,
        now: Timestamp,
        calendar: &Calendar,
        days: &[Date],
    ) -> Result<Seen, sqlx::Error> {
        // today and the next day are in it too, for when they are over
        self.earlier.retain(|day, _| days.first().is_none_or(|first| day >= first));
        let mut seen = Seen::default();
        let mut all = Vec::new();
        for day in days {
            let files = self.folders.of_day(*day);
            seen.problems.extend(files.as_ref().err().map(|e| format!("those of {}: {e}", in_words(*day))));
            let is_empty = files.as_ref().is_ok_and(|files| files.iter().all(Vec::is_empty));
            // also those that wait for an earlier one, so that they can go on at once
            all.push((*day, is_empty, self.earlier.entry(*day).or_default().look(now, files.ok())));
        }

        let loaded = reference::loaded_so_far(db).await?;
        // before the first day of all nothing was missed
        let Some(first) = loaded.values().map(|(first, _)| *first).min() else { return Ok(seen) };
        let can_get_contracts = |segment: Segment, day: Date| {
            calendar.closed(segment, day).is_none() && loaded.get(&segment).is_none_or(|(_, last)| *last < day)
        };
        for (day, is_empty, next) in all {
            if (day < first || is_empty) && runs::standing(db, day).await?.is_none() {
                self.problems.remove(&(Job::Load, Some(day)));
                continue;
            }
            match next {
                Next::Nothing => continue,
                Next::Wait => {}
                Next::Load(files) => {
                    let result = self.load(db, day, false, now).await;
                    let is_busy = self.is_busy(now, &result);
                    let is_done = !is_busy && self.note(db, Job::Load, Some(day), result.as_ref().err()).await?;
                    // a refused file is no error of the load, but its segment is without contracts then
                    let waiting: Vec<_> = Segment::ALL.into_iter().filter(|s| can_get_contracts(*s, day)).collect();
                    let refused = result.map(|report| report.refused_contracts(&waiting)).unwrap_or_default();
                    let of_day = self.earlier.entry(day).or_default();
                    if !is_busy && (!is_done || !refused.is_empty()) {
                        of_day.failed(now, Some(files.clone()));
                    }
                    if !refused.is_empty() {
                        self.problems.insert((Job::Load, Some(day)), refused.join("; "));
                    }
                    if is_done {
                        self.closed_at = None;
                    }
                    // the same files come to the same, so from the last try on it takes others
                    if is_done && (refused.is_empty() || !of_day.has_tries_left()) {
                        of_day.loaded(files);
                        continue;
                    }
                }
            }
            let is_missed = !is_empty && Segment::ALL.into_iter().any(|s| can_get_contracts(s, day));
            if is_missed && self.earlier.get(&day).is_some_and(|of_day| of_day.has_tries_left()) {
                seen.comes_first = Some(day);
                return Ok(seen);
            }
        }
        Ok(seen)
    }
}
