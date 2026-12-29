//! What the status page says about the days: what is loaded, what is missing, and what waits to be closed.

use std::collections::BTreeMap;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use kernel::{Check, Segment, State, ist};
use positions::{Closing, Comparison};
use reference::{Calendar, DayState, in_words};

use crate::domain::report::Report;
use crate::domain::run::Job;

/// By this time today's files are late: the exchanges open soon.
const LATE: (i8, i8) = (8, 45);

/// From this day of December on the holidays of the next year are asked for.
const NEXT_YEAR_FROM: i8 = 15;

/// How long lists in a line may get.
const MOST: usize = 6;

const OPENING: &str = "Opening positions";

/// As long as a load by hand waits for its turn.
const BUSY_AT_MOST: SignedDuration = SignedDuration::from_secs(120);

/// How a day stood after its last load that changed something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub report: Report,
    pub since: Timestamp,
}

fn is_late(day: Date, now: Timestamp) -> bool {
    ist::at(day, LATE.0, LATE.1) <= now
}

/// `days` are those that are loaded now, with how they stand.
pub fn files(calendar: &Calendar, now: Timestamp, days: &[(Date, Option<Standing>)]) -> Vec<Check> {
    let today = ist::from_utc(now).date();
    let mut out = Vec::new();
    if Segment::ALL.into_iter().all(|s| calendar.closed(s, today).is_some()) {
        out.push(Check::new("Files of today", State::Ok, "no exchange trades today"));
    }
    for (day, standing) in days {
        let name = if *day == today { "Files of today".to_string() } else { format!("Files of {}", in_words(*day)) };
        out.push(files_of(name, standing.as_ref(), is_late(*day, now)));
    }
    out
}

/// Until a first day is loaded, missing files are not a fault of a program that has only just been set up.
pub fn before_the_first_day(mut checks: Vec<Check>) -> Vec<Check> {
    for check in &mut checks {
        check.state = check.state.min(State::Warning);
    }
    checks
}

fn files_of(name: String, standing: Option<&Standing>, late: bool) -> Check {
    let Some(Standing { report, since }) = standing else {
        let (state, detail) =
            if late { (State::Failed, "nothing is loaded") } else { (State::Waiting, "nothing is there yet") };
        return Check::new(name, state, detail);
    };
    let (refused, misses) = (report.refused(), report.misses());
    let since = ist::from_utc(*since).strftime("%H:%M on %-d %b");
    if refused.is_empty() && misses.is_empty() {
        let complete = format!("complete since {since}");
        // such as a file that is the same as the day before, because nobody has replaced it
        return match report.warnings.is_empty() {
            true => Check::new(name, State::Ok, complete),
            false => Check::new(name, State::Warning, format!("{complete}; {}", short(&report.warnings, "; "))),
        };
    }
    let state = match (late, !refused.is_empty()) {
        (true, _) if !report.is_good() => State::Failed,
        (true, _) | (false, true) => State::Warning,
        (false, false) => State::Waiting,
    };
    let what = if late { "missing" } else { "still to come" };
    // somebody has brought a refused file and has to hear of it, however much is missing
    let mut parts = refused;
    if !misses.is_empty() {
        parts.push(format!("{what}: {}", short(&misses, "; ")));
    }
    Check::new(name, state, format!("{}; last change at {since}", parts.join("; ")))
}

/// Nobody can load or close while somebody else changes the days, which takes a moment and no more.
pub fn busy(since: Timestamp, now: Timestamp) -> Option<Check> {
    if now.duration_since(since) < BUSY_AT_MOST {
        return None;
    }
    let since = ist::from_utc(since).strftime("%H:%M on %-d %b");
    let detail = format!("somebody else has been changing them since {since}, so nothing is loaded or closed");
    Some(Check::new("Changes of the days", State::Failed, detail))
}

/// Today waits for a day that was missed, because that one cannot be loaded any more afterwards.
pub fn comes_first(day: Date, since: Timestamp, now: Timestamp) -> Check {
    let state = if now.duration_since(since) < BUSY_AT_MOST { State::Waiting } else { State::Warning };
    let since = ist::from_utc(since).strftime("%H:%M on %-d %b");
    let detail = format!(
        "{} was missed and is loaded before today. That has waited since {since}, until no file in its folder changes any \
         more or its load is tried again",
        in_words(day)
    );
    Check::new("Missed day", state, detail)
}

/// One line for each job whose last try has failed.
pub fn faults(problems: &BTreeMap<(Job, Option<Date>), String>) -> Vec<Check> {
    let mut out: Vec<Check> = Vec::new();
    for ((job, day), problem) in problems {
        let detail = day.map_or(problem.clone(), |day| format!("{}: {problem}", in_words(day)));
        match out.last_mut() {
            Some(check) if check.name == job.label() => check.detail += &format!("; {detail}"),
            _ => out.push(Check::new(job.label(), State::Failed, detail)),
        }
    }
    out
}

/// What became of the days that ended, in the order in which they were looked at. `None` until somebody has looked.
pub fn closings(now: Timestamp, all: Option<&[(Date, Segment, Closing)]>) -> Check {
    const NAME: &str = "Days to close";
    let Some(all) = all else { return Check::new(NAME, State::Waiting, "nobody has looked at them yet") };
    let today = ist::from_utc(now).date();
    let mut worst = State::Ok;
    let mut waiting: Vec<(Date, Closing, Vec<&str>)> = Vec::new();
    for (day, segment, closing) in all.iter().filter(|(day, ..)| *day < today) {
        if matches!(closing, Closing::Done { .. } | Closing::Unchanged) {
            continue;
        }
        // the morning after is early enough
        let late = day.tomorrow().is_ok_and(|next| is_late(next, now));
        worst = worst.max(if late { State::Warning } else { State::Waiting });
        match waiting.iter_mut().find(|(of, same, _)| (of, same) == (day, closing)) {
            Some((.., segments)) => segments.push(segment.label()),
            None => waiting.push((*day, *closing, vec![segment.label()])),
        }
    }
    if waiting.is_empty() {
        return Check::new(NAME, State::Ok, "every day that ended has its result");
    }
    let one = |(day, closing, segments): (Date, Closing, Vec<&str>)| {
        let why = match (closing, segments.len()) {
            (Closing::WaitsForPrices, 1) => "waits for its closing prices",
            (Closing::WaitsForPrices, _) => "wait for their closing prices",
            (Closing::WaitsForOpening, _) => "had no opening positions",
            (_, 1) => "was never loaded",
            _ => "were never loaded",
        };
        format!("{} of {} {why}", segments.join(", "), in_words(day))
    };
    let is_late_file = |(_, closing, _): &(Date, Closing, Vec<&str>)| *closing == Closing::WaitsForPrices;
    let place = if worst == State::Warning && waiting.iter().any(is_late_file) {
        ". Closing prices belong into the folder of the trading day after"
    } else {
        ""
    };
    let waiting: Vec<String> = waiting.into_iter().map(one).collect();
    Check::new(NAME, worst, short(&waiting, "; ") + place)
}

/// What a line about the opening of `day` is called.
pub fn opening_name(day: Date, today: Date) -> String {
    if day == today { OPENING.into() } else { format!("{OPENING} of {}", in_words(day)) }
}

/// Our own count opened the day. `clients` are those who would open with something else by now.
pub fn own_opening(day: Date, clients: usize) -> Check {
    let day = in_words(day);
    let mut detail = format!("{day} was opened from our own closing positions, because the broker's file is missing");
    if clients > 0 {
        let whom = if clients == 1 { "one client".to_string() } else { format!("{clients} clients") };
        detail += &format!(
            "; for {whom} something of the day before has changed since: open the day from our own positions again"
        );
    }
    Check::new(OPENING, State::Warning, detail)
}

/// Whether our own count says the same as the broker's file. `waiting` are the segments whose day before is not closed.
pub fn brokers_opening(day: Date, seen: Option<&Comparison>, waiting: &[(Segment, Date)]) -> Check {
    const NAME: &str = OPENING;
    let day = in_words(day);
    let Some(seen) = seen else {
        return Check::new(NAME, State::Ok, format!("the broker's file of {day}; no day before it is closed yet"));
    };
    let (state, mut detail) = match seen.differences.len() {
        0 => (State::Ok, format!("the {} positions in the broker's file of {day} are also ours", seen.compared)),
        n => {
            let of = seen.compared;
            let text = format!("{n} of {of} positions in the broker's file of {day} are not the same as ours");
            (State::Warning, format!("{text}: see compare-opening"))
        }
    };
    if !waiting.is_empty() {
        let names: Vec<&str> = waiting.iter().map(|(segment, _)| segment.label()).collect();
        detail += &format!("; not compared, because the day before is not closed: {}", names.join(", "));
    }
    Check::new(NAME, state, detail)
}

/// The holiday lists that are missing, or will be soon.
pub fn holidays(calendar: &Calendar, now: Timestamp) -> Check {
    const NAME: &str = "Holiday lists";
    let today = ist::from_utc(now).date();
    let next = Date::new(today.year() + 1, 1, 1).expect("the years go on");
    let mut asked_for = vec![today];
    if today.month() == 12 && today.day() >= NEXT_YEAR_FROM {
        asked_for.push(next);
    }
    for day in asked_for {
        let unknown: Vec<&str> =
            Segment::ALL.into_iter().filter(|s| !calendar.knows_year(*s, day)).map(Segment::label).collect();
        if !unknown.is_empty() {
            let detail = format!("the list of {} is missing for {}", day.year(), unknown.join(", "));
            return Check::new(NAME, State::Warning, format!("{detail}; every weekday counts as open"));
        }
    }
    Check::new(NAME, State::Ok, "loaded")
}

fn short(all: &[String], between: &str) -> String {
    let more = all.len().saturating_sub(MOST);
    let mut out = all[..all.len() - more].join(between);
    if more > 0 {
        out += &format!("{between}and {more} more");
    }
    out
}

/// Whether anything of the day is worth a second look.
pub fn needs_a_look(report: &Report) -> bool {
    !report.is_good() || report.segments.iter().any(|s| s.state == DayState::ReadyWithGaps)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Closure, Holiday};

    use super::*;
    use crate::domain::input::Input;
    use crate::domain::report::{FileReport, Outcome, SegmentReport};

    const TUESDAY: Date = date(2026, 12, 29);

    fn standing(state: DayState, notes: &[&str], files: Vec<FileReport>) -> Option<Standing> {
        let notes = notes.iter().map(|n| n.to_string()).collect();
        let segments = vec![SegmentReport { segment: Segment::NseFo, state, notes }];
        let report = Report { day: TUESDAY, segments, files, unused: vec![], warnings: vec![] };
        Some(Standing { report, since: ist::at(TUESDAY, 8, 12) })
    }

    fn one(now: Timestamp, day: Date, standing: Option<Standing>) -> Check {
        files(&Calendar::default(), now, &[(day, standing)]).remove(0)
    }

    #[test]
    fn r5_what_is_missing_is_a_fault_from_a_quarter_to_nine_on() {
        let missing = || standing(DayState::NotReady, &["its contracts are missing"], vec![]);
        let early = one(ist::at(TUESDAY, 8, 44), TUESDAY, missing());
        let text = "still to come: NSE F&O: its contracts are missing; last change at 08:12 on 29 Dec";
        assert_eq!((early.state, &early.detail[..]), (State::Waiting, text));
        let late = one(ist::at(TUESDAY, 8, 45), TUESDAY, missing());
        assert_eq!((late.name.as_str(), late.state), ("Files of today", State::Failed));
        assert!(late.detail.starts_with("missing: "), "{}", late.detail);

        let gap = || standing(DayState::ReadyWithGaps, &["the closing prices of 28 Dec 2026 are missing"], vec![]);
        assert_eq!(one(ist::at(TUESDAY, 9, 0), TUESDAY, gap()).state, State::Warning, "the rest can be calculated");
        assert_eq!(one(ist::at(TUESDAY, 9, 0), TUESDAY, None).state, State::Failed);
        assert_eq!(one(ist::at(TUESDAY, 7, 0), TUESDAY, None).state, State::Waiting);
        let whole = one(ist::at(TUESDAY, 9, 0), TUESDAY, standing(DayState::Ready, &[], vec![]));
        assert_eq!((whole.state, &whole.detail[..]), (State::Ok, "complete since 08:12 on 29 Dec"));
        let mut old = standing(DayState::Ready, &[], vec![]).unwrap();
        old.report.warnings.push("Funds: the same file as on 28 Dec 2026".into());
        let old = one(ist::at(TUESDAY, 9, 0), TUESDAY, Some(old));
        assert_eq!(old.state, State::Warning);
        assert!(old.detail.ends_with("; Funds: the same file as on 28 Dec 2026"), "{}", old.detail);
    }

    #[test]
    fn a_new_installation_has_not_failed_before_its_first_day() {
        let late = || files(&Calendar::default(), ist::at(TUESDAY, 9, 0), &[(TUESDAY, None)]);
        assert_eq!(late()[0].state, State::Failed);
        assert_eq!(before_the_first_day(late())[0].state, State::Warning);
    }

    #[test]
    fn e2_a_refused_file_is_named_at_once() {
        let file = FileReport::new(Input::Funds, Some("funds.csv"), Outcome::Refused, vec!["it is empty".into()]);
        let check = one(ist::at(TUESDAY, 16, 0), date(2026, 12, 30), standing(DayState::Ready, &[], vec![file]));
        assert_eq!((check.name.as_str(), check.state), ("Files of 30 Dec 2026", State::Warning));
        let text = "Funds refused: it is empty (funds.csv); last change at 08:12 on 29 Dec";
        assert_eq!(check.detail, text);
    }

    #[test]
    fn e2_a_refused_file_is_named_before_all_that_is_missing() {
        let missing = FileReport::new(Input::BanList, None, Outcome::Missing, vec![]);
        let refused = |name: &str| FileReport::new(Input::Funds, Some(name), Outcome::Refused, vec!["no".into()]);
        let mut report = standing(DayState::NotReady, &[], vec![missing]).unwrap().report;
        let segment =
            |segment| SegmentReport { segment, state: DayState::NotReady, notes: vec!["x".into(), "y".into()] };
        report.segments = Segment::ALL.map(segment).into();
        report.files.extend(["1", "2", "3", "4", "5", "6", "7"].map(refused));
        let late = files_of("x".into(), Some(&Standing { report, since: ist::at(TUESDAY, 8, 12) }), true);
        let all = ["1", "2", "3", "4", "5", "6", "7"].map(|name| format!("Funds refused: no ({name})")).join("; ");
        assert!(late.detail.starts_with(&format!("{all}; missing: NSE cash: x; ")), "{}", late.detail);
        assert!(late.detail.ends_with("; and 7 more; last change at 08:12 on 29 Dec"), "{}", late.detail);
    }

    #[test]
    fn a_day_without_trading_says_so() {
        let checks = files(&Calendar::default(), ist::at(date(2026, 12, 27), 12, 0), &[(date(2026, 12, 28), None)]);
        assert_eq!((checks[0].state, &checks[0].detail[..]), (State::Ok, "no exchange trades today"));
        assert_eq!((checks[1].name.as_str(), checks[1].state), ("Files of 28 Dec 2026", State::Waiting));
    }

    #[test]
    fn r18_a_day_that_was_opened_without_the_file_of_the_broker_warns() {
        let own = own_opening(TUESDAY, 0);
        let text = "29 Dec 2026 was opened from our own closing positions, because the broker's file is missing";
        assert_eq!((own.state, &own.detail[..]), (State::Warning, text));
        let more =
            "; for one client something of the day before has changed since: open the day from our own positions again";
        assert_eq!(own_opening(TUESDAY, 1).detail, format!("{text}{more}"));
    }

    #[test]
    fn r17_what_was_not_compared_is_named_beside_what_was() {
        let nothing_closed = brokers_opening(TUESDAY, None, &[]);
        assert_eq!((nothing_closed.state, nothing_closed.detail.contains("no day before it")), (State::Ok, true));

        let same = Comparison { differences: vec![], compared: 7 };
        let partly = brokers_opening(TUESDAY, Some(&same), &[(Segment::Mcx, date(2026, 12, 28))]);
        let text = "the 7 positions in the broker's file of 29 Dec 2026 are also ours; not compared, because the day before \
                    is not closed: MCX";
        assert_eq!((partly.state, &partly.detail[..]), (State::Ok, text));
    }

    #[test]
    fn r14_a_day_without_closing_prices_is_named_from_the_next_morning_on() {
        let monday = date(2026, 12, 28);
        let all = [
            (monday, Segment::NseFo, Closing::Unchanged),
            (monday, Segment::Mcx, Closing::WaitsForPrices),
            (TUESDAY, Segment::NseFo, Closing::WaitsForPrices),
        ];
        assert_eq!(closings(ist::at(monday, 23, 0), Some(&all)).state, State::Ok, "the evening of the day itself");
        assert_eq!(closings(ist::at(TUESDAY, 1, 0), Some(&all)).state, State::Waiting);
        let late = closings(ist::at(TUESDAY, 9, 0), Some(&all));
        assert_eq!(late.state, State::Warning);
        let text = "MCX of 28 Dec 2026 waits for its closing prices. Closing prices belong into the folder of the trading \
                    day after";
        assert_eq!(late.detail, text);
        assert_eq!(closings(ist::at(TUESDAY, 9, 0), Some(&all[..1])).state, State::Ok);
    }

    #[test]
    fn r14_a_segment_that_was_never_loaded_is_named_and_those_of_one_day_together() {
        let never = |segment| (TUESDAY, segment, Closing::NeverLoaded);
        let all = [never(Segment::NseCash), never(Segment::NseFo), (TUESDAY, Segment::Mcx, Closing::WaitsForPrices)];
        let check = closings(ist::at(date(2026, 12, 30), 9, 0), Some(&all));
        let text =
            "NSE cash, NSE F&O of 29 Dec 2026 were never loaded; MCX of 29 Dec 2026 waits for its closing prices.";
        assert_eq!((check.state, check.detail.starts_with(text)), (State::Warning, true), "{}", check.detail);
        let one = closings(ist::at(date(2026, 12, 30), 9, 0), Some(&all[..1]));
        assert_eq!(one.detail, "NSE cash of 29 Dec 2026 was never loaded");
    }

    #[test]
    fn r4_a_missed_day_that_holds_up_today_for_long_is_a_warning() {
        let since = ist::at(TUESDAY, 9, 0);
        let after = |seconds| comes_first(date(2026, 12, 28), since, since + SignedDuration::from_secs(seconds)).state;
        assert_eq!((after(10), after(119), after(120)), (State::Waiting, State::Waiting, State::Warning));
    }

    #[test]
    fn e1_what_failed_has_one_line_for_each_job_with_every_day() {
        let monday = date(2026, 12, 28);
        let all = [((Job::Load, Some(TUESDAY)), "b"), ((Job::Load, Some(monday)), "a"), ((Job::CleanUp, None), "c")];
        let checks = faults(&all.map(|(of, problem)| (of, problem.to_string())).into());
        let lines: Vec<_> = checks.iter().map(|c| (&c.name[..], c.state, &c.detail[..])).collect();
        let loads = ("Load of a day", State::Failed, "28 Dec 2026: a; 29 Dec 2026: b");
        assert_eq!(lines, [loads, ("Clean-up", State::Failed, "c")]);
    }

    #[test]
    fn r6_the_holidays_of_the_next_year_are_asked_for_in_the_middle_of_december() {
        let holiday = |segment| Holiday {
            segment,
            date: date(2026, 1, 26),
            closure: Closure::Full,
            occasion: "Republic Day".into(),
        };
        let calendar = Calendar::new(Segment::ALL.map(holiday));
        assert_eq!(holidays(&calendar, ist::at(date(2026, 12, 14), 12, 0)).state, State::Ok);
        let asked = holidays(&calendar, ist::at(date(2026, 12, 15), 0, 0));
        assert_eq!(asked.state, State::Warning);
        assert!(asked.detail.starts_with("the list of 2027 is missing for NSE cash, "), "{}", asked.detail);
    }

    #[test]
    fn e4_without_a_holiday_list_every_weekday_counts_as_open_and_a_warning_says_so() {
        let unknown = holidays(&Calendar::default(), ist::at(date(2026, 6, 1), 12, 0));
        assert_eq!(unknown.state, State::Warning);
        assert!(unknown.detail.starts_with("the list of 2026 is missing"), "{}", unknown.detail);
        assert!(unknown.detail.ends_with("; every weekday counts as open"), "{}", unknown.detail);
    }
}
