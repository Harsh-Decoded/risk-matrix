//! The trading days that have ended. Their files can still be corrected, and one that was missed is made up for.

use std::collections::BTreeMap;
use std::io;

use jiff::Timestamp;
use jiff::civil::Date;
use sqlx::PgConnection;

use super::{Automatic, DayMarks, TRY_AGAIN_AFTER};
use crate::adapters::runs;
use crate::domain::plan::Settling;
use crate::domain::run::Job;

/// So often a missed day is tried before the days after it are loaded, which ends its chance.
const TRIES: u32 = 2;

#[derive(Debug, Default)]
pub(super) struct EarlierDays {
    files: Settling<Vec<(Date, DayMarks)>>,
    /// What each day was loaded from the last time.
    pub(super) loaded_from: BTreeMap<Date, DayMarks>,
    /// How often a load has failed since the last good one, and when it did.
    failed: BTreeMap<Date, (u32, Timestamp)>,
}

impl Automatic {
    /// The files of `days`. A folder that cannot be looked at leaves out its own day only.
    pub(super) fn look_back(&self, days: &[Date]) -> (Vec<(Date, DayMarks)>, Vec<(Date, io::Error)>) {
        let (mut found, mut problems) = (Vec::new(), Vec::new());
        for day in days {
            match self.folders.of_day(*day) {
                Ok(files) => found.push((*day, files)),
                Err(e) => problems.push((*day, e)),
            }
        }
        (found, problems)
    }

    /// Loads a day once more when its files are different, and one that was missed when it has files. When only a
    /// standing list has changed, every day stays as it is. Gives the missed day for which the later ones have to wait:
    /// contracts cannot be loaded for a day before the latest one.
    pub(super) async fn load_earlier_days(
        &mut self,
        db: &mut PgConnection,
        now: Timestamp,
        found: Vec<(Date, DayMarks)>,
    ) -> Result<Option<Date>, sqlx::Error> {
        let missed = missed(db, &found).await?;
        let is_here = |day: &Date| found.iter().any(|(of, _)| of == day);
        self.earlier.loaded_from.retain(|day, _| found.first().is_none_or(|(first, _)| day >= first));
        self.earlier.failed.retain(|day, _| is_here(day));
        let Some(found) = self.earlier.files.look(now, found).cloned() else { return Ok(missed.first().copied()) };
        for (day, files) in found {
            let is_missed = missed.contains(&day);
            let failed = self.earlier.failed.get(&day).copied();
            if let Some((times, at)) = failed
                && now.duration_since(at) < TRY_AGAIN_AFTER
            {
                if is_missed && times < TRIES {
                    return Ok(Some(day));
                }
                continue;
            }
            if self.earlier.loaded_from.get(&day) == Some(&files) {
                continue;
            }
            if is_missed || runs::standing(db, day).await?.is_some() {
                let result = self.load(db, &[day], false, now).await;
                if self.is_busy(now, &result) {
                    return Ok(missed.into_iter().find(|of| *of >= day));
                }
                if !self.note(db, Job::Load, Some(day), result.as_ref().err()).await? {
                    let times = failed.map_or(0, |(times, _)| times) + 1;
                    self.earlier.failed.insert(day, (times, now));
                    if is_missed && times < TRIES {
                        return Ok(Some(day));
                    }
                    continue;
                }
                self.closed_at = None;
            } else {
                // a later day is loaded by now, so nothing can be done about it
                self.problems.remove(&(Job::Load, Some(day)));
            }
            self.earlier.failed.remove(&day);
            self.earlier.loaded_from.insert(day, files);
        }
        Ok(None)
    }
}

/// Those that were never loaded, have files, and come after everything that is loaded. Before the first day of all,
/// nothing was missed.
async fn missed(db: &mut PgConnection, found: &[(Date, DayMarks)]) -> Result<Vec<Date>, sqlx::Error> {
    let Some(newest) = reference::newest_day(db, Date::MAX).await? else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for (day, files) in found {
        if *day > newest && files.iter().any(|m| !m.is_empty()) && runs::standing(db, *day).await?.is_none() {
            out.push(*day);
        }
    }
    Ok(out)
}
