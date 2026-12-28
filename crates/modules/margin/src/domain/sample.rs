//! The moments of a day whose margins are kept: at random, as the clearing corporations look, and at each close.

use jiff::{SignedDuration, Timestamp};
use kernel::{Segment, ist};
use reference::Hours;

const RANDOM_IN_THE_DAY: i64 = 4;
const RANDOM_IN_THE_EVENING: i64 = 3;
const EVENING: (i8, i8) = (17, 0);
/// A margin taken later than this says nothing about the moment that was meant.
const MOST_DELAY: SignedDuration = SignedDuration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Random,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Unique within the day.
    pub number: i16,
    pub kind: SampleKind,
    pub at: Timestamp,
    pub taken_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleState {
    Planned,
    /// Its moment has come and it can still be taken.
    Due,
    Taken,
    Missed,
}

impl Sample {
    pub fn state(&self, now: Timestamp) -> SampleState {
        match self.taken_at {
            Some(_) => SampleState::Taken,
            None if now < self.at => SampleState::Planned,
            None if now <= self.at + MOST_DELAY => SampleState::Due,
            None => SampleState::Missed,
        }
    }

    /// The segments whose margin counts at this moment: those that trade then, or those that close then.
    pub fn covers(&self, hours: &Hours) -> bool {
        match self.kind {
            SampleKind::Random => hours.contain(self.at),
            SampleKind::Close => hours.close == self.at,
        }
    }
}

/// The samples of a day beyond those that are `known`: all of them at first, and later those of a segment that was
/// loaded after the others. `hours` are those of the segments that trade on the day, and `random` gives any number.
pub fn plan(hours: &[(Segment, Hours)], known: &[Sample], mut random: impl FnMut() -> u64) -> Vec<Sample> {
    let mut moments = Vec::new();
    let mut spread = |from: Timestamp, to: Timestamp, parts: i64| {
        let part = (to.as_second() - from.as_second()) / parts;
        if part <= 0 || known.iter().any(|s| s.kind == SampleKind::Random && from <= s.at && s.at < to) {
            return;
        }
        for nth in 0..parts {
            let into = i64::try_from(random() % part.unsigned_abs()).expect("less than a day");
            let at = Timestamp::from_second(from.as_second() + nth * part + into).expect("within the day");
            moments.push((at, SampleKind::Random));
        }
    };
    let mcx = hours.iter().find(|(s, _)| *s == Segment::Mcx).map(|(_, h)| *h);
    let evening = mcx.map(|h| ist::at(ist::from_utc(h.open).date(), EVENING.0, EVENING.1));
    // the exchanges for shares set the day, and MCX only when they are closed
    let shares = Segment::ALL.into_iter().find_map(|s| hours.iter().find(|(of, _)| *of == s && s != Segment::Mcx));
    let daytime = shares.map(|(_, h)| (h.open, h.close));
    if let Some((from, to)) = daytime.or(mcx.zip(evening).map(|(h, evening)| (h.open, h.close.min(evening)))) {
        spread(from, to, RANDOM_IN_THE_DAY);
    }
    if let Some((mcx, evening)) = mcx.zip(evening) {
        spread(mcx.open.max(evening), mcx.close, RANDOM_IN_THE_EVENING);
    }
    let is_new = |at: &Timestamp| !known.iter().any(|s| (s.kind, s.at) == (SampleKind::Close, *at));
    let mut closes: Vec<_> =
        hours.iter().map(|(_, h)| h.close).filter(is_new).map(|at| (at, SampleKind::Close)).collect();
    closes.sort_by_key(|(at, _)| *at);
    closes.dedup();
    moments.extend(closes);
    moments.sort_by_key(|(at, _)| *at);
    let last = known.iter().map(|s| s.number).max().unwrap_or(0);
    (last + 1..).zip(moments).map(|(number, (at, kind))| Sample { number, kind, at, taken_at: None }).collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};
    use reference::{Calendar, Closure, Holiday};

    use super::*;

    const DAY: Date = date(2027, 1, 4);

    fn samples_of(calendar: &Calendar, random: u64) -> Vec<(SampleKind, String)> {
        let hours: Vec<_> = Segment::ALL.into_iter().filter_map(|s| Some((s, calendar.hours(s, DAY)?))).collect();
        let samples = plan(&hours, &[], || random);
        assert!(samples.is_sorted_by_key(|s| s.at));
        samples.iter().map(|s| (s.kind, ist::from_utc(s.at).strftime("%H:%M:%S").to_string())).collect()
    }

    fn times(samples: &[(SampleKind, String)], kind: SampleKind) -> Vec<&str> {
        samples.iter().filter(|(k, _)| *k == kind).map(|(_, at)| at.as_str()).collect()
    }

    fn closed(segments: &[Segment], closure: Closure) -> Calendar {
        Calendar::new(segments.iter().map(|segment| Holiday {
            segment: *segment,
            date: DAY,
            closure,
            occasion: "Made up".into(),
        }))
    }

    #[test]
    fn r13_four_random_times_in_the_day_three_in_the_evening_and_each_close() {
        let samples = samples_of(&Calendar::default(), 0);
        assert_eq!(
            times(&samples, SampleKind::Random),
            ["09:15:00", "10:48:45", "12:22:30", "13:56:15", "17:00:00", "19:18:20", "21:36:40"]
        );
        assert_eq!(times(&samples, SampleKind::Close), ["15:30:00", "15:45:00", "17:00:00", "23:55:00"]);
    }

    #[test]
    fn r13_a_random_time_stays_in_its_part_of_the_day() {
        let last = samples_of(&Calendar::default(), 93 * 60 + 44);
        assert_eq!(times(&last, SampleKind::Random)[..4], ["10:48:44", "12:22:29", "13:56:14", "15:29:59"]);
    }

    #[test]
    fn r13_on_a_holiday_of_the_share_exchanges_only_mcx_counts() {
        let shares = &Segment::ALL[..5];
        let evening_only = Calendar::new(
            shares
                .iter()
                .map(|s| (*s, Closure::Full))
                .chain([(Segment::Mcx, Closure::Morning)])
                .map(|(segment, closure)| Holiday { segment, date: DAY, closure, occasion: "Made up".into() }),
        );
        let samples = samples_of(&evening_only, 0);
        assert_eq!(times(&samples, SampleKind::Random), ["17:00:00", "19:18:20", "21:36:40"]);
        assert_eq!(times(&samples, SampleKind::Close), ["23:55:00"]);

        let all_day = samples_of(&closed(shares, Closure::Full), 0);
        assert_eq!(times(&all_day, SampleKind::Random)[..4], ["09:00:00", "11:00:00", "13:00:00", "15:00:00"]);
        assert!(samples_of(&closed(&Segment::ALL, Closure::Full), 0).is_empty());
    }

    #[test]
    fn r13_a_segment_that_is_loaded_later_adds_its_moments() {
        let hours: Vec<_> = Segment::ALL.map(|s| (s, Calendar::default().hours(s, DAY).unwrap())).into();
        let (shares, mcx) = hours.split_at(5);
        let known = plan(shares, &[], || 0);
        let more = plan(&hours, &known, || 0);
        let at = |samples: &[Sample]| -> Vec<String> {
            samples.iter().map(|s| ist::from_utc(s.at).strftime("%H:%M").to_string()).collect()
        };
        assert_eq!(at(&more), ["17:00", "19:18", "21:36", "23:55"]);
        assert_eq!(more[0].number, known.last().unwrap().number + 1);
        let all = [known, more].concat();
        assert!(plan(&hours, &all, || 0).is_empty(), "nothing is planned twice");
        // the other way round, the random moments of the day are there already
        let more = plan(&hours, &plan(mcx, &[], || 0), || 0);
        assert_eq!(at(&more), ["15:30", "15:45", "17:00"]);
    }

    #[test]
    fn r13_a_sample_counts_the_segments_that_trade_or_close_then() {
        let hours = |segment| Calendar::default().hours(segment, DAY).unwrap();
        let sample = |kind, hour, minute| Sample { number: 1, kind, at: ist::at(DAY, hour, minute), taken_at: None };
        let covered = |sample: Sample| -> Vec<Segment> {
            Segment::ALL.into_iter().filter(|s| sample.covers(&hours(*s))).collect()
        };
        assert_eq!(covered(sample(SampleKind::Random, 11, 0)), Segment::ALL);
        assert_eq!(covered(sample(SampleKind::Random, 18, 0)), [Segment::Mcx]);
        assert_eq!(covered(sample(SampleKind::Close, 15, 30)), [Segment::NseCash, Segment::BseCash]);
        assert_eq!(covered(sample(SampleKind::Close, 15, 45)), [Segment::NseFo, Segment::BseFo]);
    }

    #[test]
    fn e6_a_sample_that_nobody_took_in_time_is_missed() {
        let at = ist::at(DAY, 11, 0);
        let sample = Sample { number: 1, kind: SampleKind::Random, at, taken_at: None };
        let after = |seconds| sample.state(at + SignedDuration::from_secs(seconds));
        assert_eq!((after(-1), after(0), after(120)), (SampleState::Planned, SampleState::Due, SampleState::Due));
        assert_eq!(after(121), SampleState::Missed);
        let taken = Sample { taken_at: Some(at), ..sample };
        assert_eq!(taken.state(at + SignedDuration::from_hours(5)), SampleState::Taken);
    }
}
