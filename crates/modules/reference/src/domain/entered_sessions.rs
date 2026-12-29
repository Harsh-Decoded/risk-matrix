//! Special trading sessions as the desk enters them: one line for all segments that have the same one.

use jiff::civil::{Date, Time};
use kernel::Segment;

use super::by_hand::{Fault, fault};
use super::calendar::SpecialSession;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionLine {
    pub date: Date,
    /// In the order of the segments, and none twice.
    pub segments: Vec<Segment>,
    pub open: Time,
    pub close: Time,
    pub occasion: String,
}

/// What a change of a line comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionChange {
    Done,
    /// What the person saw is not there any more.
    NotAsSeen,
    /// The segment has another session on that day.
    IsTaken(Segment),
}

impl SessionLine {
    /// `field` gives what stands in a field: date, segments with spaces between them, open, close and occasion.
    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let text = |name| field(name).unwrap_or_default().trim();
        let Ok(date) = text("date").parse() else { return fault("date", "pick a day") };
        let mut segments = Vec::new();
        for code in text("segments").split_whitespace() {
            match code.parse::<Segment>() {
                Ok(segment) => segments.push(segment),
                Err(_) => return fault("segments", "there is no such segment"),
            }
        }
        segments.sort_unstable();
        segments.dedup();
        if segments.is_empty() {
            return fault("segments", "pick at least one segment");
        }
        let time = |name: &'static str| {
            Time::strptime("%H:%M", text(name)).or_else(|_| fault(name, "write the time like 18:00"))
        };
        let (open, close) = (time("open")?, time("close")?);
        if close <= open {
            return fault("close", "the session must end after it begins");
        }
        let occasion = text("occasion").to_string();
        match occasion.chars().count() {
            0 => fault("occasion", "say what the session is for"),
            1..=100 => Ok(Self { date, segments, open, close, occasion }),
            _ => fault("occasion", "at most 100 letters, please"),
        }
    }

    pub fn sessions(&self) -> impl Iterator<Item = SpecialSession> + '_ {
        self.segments.iter().map(|segment| SpecialSession {
            segment: *segment,
            date: self.date,
            open: self.open,
            close: self.close,
            occasion: self.occasion.clone(),
        })
    }

    fn is_same(&self, s: &SpecialSession) -> bool {
        (self.date, self.open, self.close, &self.occasion) == (s.date, s.open, s.close, &s.occasion)
    }

    /// By day and hour.
    pub fn fold(sessions: &[SpecialSession]) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for s in sessions {
            match out.iter_mut().find(|line| line.is_same(s)) {
                Some(line) => line.segments.push(s.segment),
                None => out.push(Self {
                    date: s.date,
                    segments: vec![s.segment],
                    open: s.open,
                    close: s.close,
                    occasion: s.occasion.clone(),
                }),
            }
        }
        for line in &mut out {
            line.segments.sort_unstable();
        }
        out.sort_by_key(|line| (line.date, line.open, line.segments.first().copied()));
        out
    }
}

/// Whether `now` can take the place of `was` among the sessions there are.
pub fn judge(present: &[SpecialSession], was: Option<&SessionLine>, now: Option<&SessionLine>) -> SessionChange {
    if was.is_some_and(|was| !SessionLine::fold(present).contains(was)) {
        return SessionChange::NotAsSeen;
    }
    let is_mine = |s: &SpecialSession| was.is_some_and(|was| was.is_same(s));
    let mut others = present.iter().filter(|s| !is_mine(s));
    let wanted = |s: &SpecialSession| now.is_some_and(|now| now.date == s.date && now.segments.contains(&s.segment));
    others.find(|s| wanted(s)).map_or(SessionChange::Done, |s| SessionChange::IsTaken(s.segment))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use jiff::civil::{date, time};

    use super::*;

    const LINE: [(&str, &str); 5] = [
        ("date", "2026-11-08"),
        ("segments", "NSEFO NSECM NSEFO"),
        ("open", "18:00"),
        ("close", "19:00"),
        ("occasion", " Diwali "),
    ];

    fn read(change: Option<(&'static str, &'static str)>) -> Result<SessionLine, Fault> {
        let fields: BTreeMap<_, _> = LINE.into_iter().chain(change).collect();
        SessionLine::read(|name| fields.get(name).copied())
    }

    #[test]
    fn a_line_is_read_with_the_segments_in_order_and_once() {
        let line = read(None).unwrap();
        assert_eq!(line.segments, [Segment::NseCash, Segment::NseFo]);
        assert_eq!((line.date, line.open, line.close), (date(2026, 11, 8), time(18, 0, 0, 0), time(19, 0, 0, 0)));
        assert_eq!(line.occasion, "Diwali");
    }

    #[test]
    fn a_wrong_field_is_named() {
        let wrong = [
            ("date", "8 Nov"),
            ("segments", ""),
            ("segments", "NSEFO XYZ"),
            ("open", "6 pm"),
            ("close", "18:00"),
            ("occasion", " "),
        ];
        for (field, text) in wrong {
            assert_eq!(read(Some((field, text))).unwrap_err().field, field, "{text}");
        }
    }

    #[test]
    fn sessions_with_the_same_day_hours_and_occasion_are_one_line() {
        let line = read(None).unwrap();
        let other = read(Some(("open", "17:00"))).unwrap();
        let other = SessionLine { segments: vec![Segment::Mcx], ..other };
        let all: Vec<_> = line.sessions().chain(other.sessions()).collect();
        assert_eq!(all.len(), 3);
        assert_eq!(SessionLine::fold(&all), [other, line]);
    }

    #[test]
    fn e2_a_line_changes_only_as_it_was_seen_and_never_takes_the_place_of_another() {
        let line = read(None).unwrap();
        let present: Vec<_> = line.sessions().collect();
        let of = |segment| SessionLine { segments: vec![segment], ..line.clone() };
        let later = SessionLine { close: time(20, 0, 0, 0), ..line.clone() };
        assert_eq!(judge(&present, Some(&line), Some(&later)), SessionChange::Done);
        assert_eq!(judge(&present, Some(&line), None), SessionChange::Done);
        assert_eq!(judge(&present, Some(&later), None), SessionChange::NotAsSeen);
        assert_eq!(judge(&present, Some(&of(Segment::NseFo)), None), SessionChange::NotAsSeen, "it had two segments");
        assert_eq!(judge(&present, None, Some(&of(Segment::NseFo))), SessionChange::IsTaken(Segment::NseFo));
        assert_eq!(judge(&present, None, Some(&of(Segment::Mcx))), SessionChange::Done);
        assert_eq!(judge(&[], None, Some(&line)), SessionChange::Done);
    }
}
