//! What became of a load, in words.

use std::fmt;

use jiff::civil::Date;
use kernel::Segment;
use reference::{DayState, in_words};
use serde::{Deserialize, Serialize};

use crate::domain::input::Input;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Loaded {
        lines: usize,
        loaded: usize,
    },
    /// The same file was loaded before.
    Unchanged,
    /// The file is there, and what was loaded before it stays in use.
    Refused,
    Missing,
    /// Its turn comes when something else is there.
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileReport {
    /// What the file is, in words.
    pub what: String,
    pub file_name: Option<String>,
    pub outcome: Outcome,
    pub notes: Vec<String>,
    /// Of a file with contracts: what company actions made of those of the day before. Unlike the notes, every load finds
    /// this out anew.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
}

impl FileReport {
    pub fn new(input: Input, file_name: Option<&str>, outcome: Outcome, notes: Vec<String>) -> Self {
        Self { what: input.label(), file_name: file_name.map(Into::into), outcome, notes, changes: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentReport {
    #[serde(with = "by_code")]
    pub segment: Segment,
    #[serde(with = "State")]
    pub state: DayState,
    /// Why it is closed, or what is missing.
    pub notes: Vec<String>,
}

/// How a stored report writes a state.
#[derive(Serialize, Deserialize)]
#[serde(remote = "DayState")]
enum State {
    Closed,
    NotReady,
    ReadyWithGaps,
    Ready,
}

/// How a stored report writes a segment.
mod by_code {
    use kernel::Segment;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(segment: &Segment, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(segment.code())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Segment, D::Error> {
        let code = String::deserialize(from)?;
        code.parse().map_err(|_| D::Error::custom(format!("{code} is no segment")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub day: Date,
    pub segments: Vec<SegmentReport>,
    pub files: Vec<FileReport>,
    /// Files in the folder that nothing was done with.
    pub unused: Vec<String>,
    pub warnings: Vec<String>,
}

impl Report {
    /// Whether everything that trades can be calculated and no file was refused.
    pub fn is_good(&self) -> bool {
        let is_good = |f: &FileReport| match f.outcome {
            Outcome::Refused => false,
            // no position is known without the opening ones
            Outcome::Missing | Outcome::Waiting => f.what != Input::Opening.label(),
            Outcome::Loaded { .. } | Outcome::Unchanged => true,
        };
        self.segments.iter().all(|s| s.state != DayState::NotReady) && self.files.iter().all(is_good)
    }

    /// Whether this load has stored any file.
    pub fn has_loaded(&self) -> bool {
        self.files.iter().any(|f| matches!(f.outcome, Outcome::Loaded { .. }))
    }

    /// How the day stands after this load, when `earlier` says how it stood before. A file that is the same as before
    /// keeps what was said when it was loaded, with the warnings, and so does one that somebody took away afterwards.
    pub fn after(mut self, earlier: Option<&Self>) -> Self {
        let before = |now: &FileReport| {
            let was_it = |f: &&FileReport| match now.outcome {
                // the refused one is gone when the file is the one in use again
                Outcome::Unchanged => f.file_name == now.file_name && f.outcome != Outcome::Refused,
                Outcome::Missing => matches!(f.outcome, Outcome::Loaded { .. }),
                _ => false,
            };
            earlier?.files.iter().filter(|f| f.what == now.what).find(was_it).cloned()
        };
        for file in &mut self.files {
            if let Some(before) = before(file) {
                let of_it = format!("{}: ", before.what);
                let warnings = earlier.iter().flat_map(|e| &e.warnings).filter(|w| w.starts_with(&of_it));
                self.warnings.extend(warnings.cloned());
                *file = FileReport { changes: std::mem::take(&mut file.changes), ..before };
            }
        }
        self
    }

    /// What the day still misses, for somebody who has to see to it. Empty when nothing does.
    pub fn lacks(&self) -> Vec<String> {
        [self.refused(), self.misses()].concat()
    }

    /// The files that are there and cannot be used.
    pub fn refused(&self) -> Vec<String> {
        self.refused_of(|_| true)
    }

    /// The same of the contracts of some segments.
    pub fn refused_contracts(&self, segments: &[Segment]) -> Vec<String> {
        self.refused_of(|what| segments.iter().any(|s| what == Input::Contracts(*s).label()))
    }

    fn refused_of(&self, counts: impl Fn(&str) -> bool) -> Vec<String> {
        let refused = self.files.iter().filter(|f| f.outcome == Outcome::Refused && counts(&f.what));
        let name = |f: &FileReport| f.file_name.as_ref().map(|name| format!(" ({name})")).unwrap_or_default();
        refused.map(|f| format!("{} refused: {}{}", f.what, f.notes.join("; "), name(f))).collect()
    }

    /// What nobody has brought yet.
    pub fn misses(&self) -> Vec<String> {
        let open = self.segments.iter().filter(|s| s.state != DayState::Closed);
        let mut out: Vec<String> =
            open.flat_map(|s| s.notes.iter().map(move |note| format!("{}: {note}", s.segment.label()))).collect();
        let missing = self.files.iter().filter(|f| f.outcome == Outcome::Missing).map(|f| f.what.as_str());
        // the segments name these themselves
        let is_named = |what: &str| ["contracts", "closing prices", "index closing values"].map(|w| what.ends_with(w));
        let missing: Vec<&str> = missing.filter(|what| !is_named(what).contains(&true)).collect();
        if !missing.is_empty() {
            out.push(format!("no file for: {}", missing.join(", ")));
        }
        out
    }

    /// What this load did, in one line.
    pub fn in_one_line(&self) -> String {
        let named = |title: &str, is_it: fn(Outcome) -> bool| {
            let all: Vec<&str> = self.files.iter().filter(|f| is_it(f.outcome)).map(|f| f.what.as_str()).collect();
            (!all.is_empty()).then(|| format!("{title}: {}", all.join(", ")))
        };
        let loaded = named("loaded", |o| matches!(o, Outcome::Loaded { .. }));
        let refused = named("refused", |o| o == Outcome::Refused);
        let not_ready = self.segments.iter().filter(|s| s.state == DayState::NotReady).map(|s| s.segment.label());
        let not_ready = not_ready.collect::<Vec<_>>().join(", ");
        let not_ready = (!not_ready.is_empty()).then(|| format!("not ready: {not_ready}"));
        let parts: Vec<String> = [loaded, refused, not_ready].into_iter().flatten().collect();
        if parts.is_empty() { "no file is new, and the day is ready".into() } else { parts.join("; ") }
    }
}

/// What a segment's state follows from.
#[derive(Debug, Clone, Copy)]
pub struct Present {
    pub contracts: bool,
    pub closing_prices: bool,
    /// `None` for a segment that does not need any.
    pub index_closes: Option<bool>,
}

/// The state of a segment that trades on the day. `previous` is the trading day before.
pub fn judge(present: Present, previous: Date) -> (DayState, Vec<String>) {
    if !present.contracts {
        return (DayState::NotReady, vec!["its contracts are missing".into()]);
    }
    let mut missing = Vec::new();
    if !present.closing_prices {
        missing.push(format!("the closing prices of {} are missing", in_words(previous)));
    }
    if present.index_closes == Some(false) {
        missing.push(format!("the index closing values of {} are missing", in_words(previous)));
    }
    let state = if missing.is_empty() { DayState::Ready } else { DayState::ReadyWithGaps };
    (state, missing)
}

fn state_in_words(state: DayState) -> &'static str {
    match state {
        DayState::Closed => "closed",
        DayState::NotReady => "not ready",
        DayState::ReadyWithGaps => "ready with gaps",
        DayState::Ready => "ready",
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Trading day {}\n", in_words(self.day))?;
        for s in &self.segments {
            write!(f, "  {:<14}{}", s.segment.label(), state_in_words(s.state))?;
            if !s.notes.is_empty() {
                write!(f, ": {}", s.notes.join(", "))?;
            }
            writeln!(f)?;
        }
        if !self.files.is_empty() {
            writeln!(f, "\nFiles")?;
        }
        for file in &self.files {
            write!(f, "  {:<28}", file.what)?;
            match file.outcome {
                Outcome::Loaded { lines, loaded } => write!(f, "loaded {loaded} of {lines} lines")?,
                Outcome::Unchanged => write!(f, "the same as before, nothing to do")?,
                Outcome::Refused => write!(f, "REFUSED")?,
                Outcome::Missing => write!(f, "missing")?,
                Outcome::Waiting => write!(f, "not loaded yet")?,
            }
            if let Some(name) = &file.file_name {
                write!(f, " ({name})")?;
            }
            writeln!(f)?;
            for note in file.notes.iter().chain(&file.changes) {
                writeln!(f, "      {note}")?;
            }
        }
        for (title, lines) in [("Worth a look", &self.warnings), ("Files that were not used", &self.unused)] {
            if !lines.is_empty() {
                writeln!(f, "\n{title}")?;
                for line in lines {
                    writeln!(f, "  {line}")?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const ALL: Present = Present { contracts: true, closing_prices: true, index_closes: Some(true) };

    #[test]
    fn a_segment_without_contracts_is_not_ready_and_one_without_prices_has_gaps() {
        let previous = date(2026, 12, 24);
        assert_eq!(judge(ALL, previous), (DayState::Ready, vec![]));
        assert_eq!(judge(Present { contracts: false, ..ALL }, previous).0, DayState::NotReady);
        let (state, notes) = judge(Present { closing_prices: false, ..ALL }, previous);
        assert_eq!(state, DayState::ReadyWithGaps);
        assert_eq!(notes, ["the closing prices of 24 Dec 2026 are missing"]);
        assert_eq!(judge(Present { index_closes: Some(false), ..ALL }, previous).0, DayState::ReadyWithGaps);
        assert_eq!(judge(Present { index_closes: None, ..ALL }, previous).0, DayState::Ready);
    }

    #[test]
    fn a_result_is_good_when_everything_can_be_calculated() {
        let segment = |state| SegmentReport { segment: Segment::Mcx, state, notes: vec![] };
        let report = |state, outcome| Report {
            day: date(2026, 12, 29),
            segments: vec![segment(DayState::Closed), segment(state)],
            files: vec![FileReport::new(Input::Holidays, None, outcome, vec![])],
            unused: vec![],
            warnings: vec![],
        };
        assert!(report(DayState::ReadyWithGaps, Outcome::Missing).is_good());
        assert!(!report(DayState::NotReady, Outcome::Unchanged).is_good());
        assert!(!report(DayState::Ready, Outcome::Refused).is_good());
    }

    fn report(files: Vec<FileReport>, state: DayState, notes: &[&str]) -> Report {
        let notes = notes.iter().map(|n| n.to_string()).collect();
        let segments = vec![SegmentReport { segment: Segment::NseFo, state, notes }];
        Report { day: date(2026, 12, 29), segments, files, unused: vec!["x".into()], warnings: vec![] }
    }

    #[test]
    fn r3_a_load_that_finds_nothing_new_leaves_the_day_as_it_stood() {
        let file = |name, outcome, note: &str| {
            let notes = if note.is_empty() { vec![] } else { vec![note.to_string()] };
            FileReport::new(Input::Contracts(Segment::NseFo), Some(name), outcome, notes)
        };
        let loaded = file("a.csv", Outcome::Loaded { lines: 5, loaded: 4 }, "1 line left out");
        let first = report(vec![loaded.clone()], DayState::Ready, &[]);
        let same = report(vec![file("a.csv", Outcome::Unchanged, "")], DayState::Ready, &[]);
        assert_eq!(same.clone().after(Some(&first)), first);
        assert_eq!(same.clone().after(None), same);
        let other = report(vec![file("b.csv", Outcome::Unchanged, "")], DayState::Ready, &[]);
        assert_eq!(other.clone().after(Some(&first)), other, "another file has its own fate");
        let gone = FileReport::new(Input::Contracts(Segment::NseFo), None, Outcome::Missing, vec![]);
        assert_eq!(report(vec![gone], DayState::Ready, &[]).after(Some(&first)), first, "it was loaded");
        let refused = report(vec![file("a.csv", Outcome::Refused, "too short")], DayState::Ready, &[]);
        assert_ne!(refused.after(Some(&first)), first);
    }

    #[test]
    fn r3_a_warning_about_a_file_stays_until_another_file_is_loaded() {
        let file = |outcome| FileReport::new(Input::Funds, Some("funds.csv"), outcome, vec![]);
        let loaded = || file(Outcome::Loaded { lines: 5, loaded: 5 });
        let mut first = report(vec![loaded()], DayState::Ready, &[]);
        let old = "Funds: the same file as on 28 Dec 2026".to_string();
        first.warnings = vec![old.clone(), "about something else".into()];
        let later = report(vec![file(Outcome::Unchanged)], DayState::Ready, &[]).after(Some(&first));
        assert_eq!(later.warnings, [old]);
        assert_eq!(report(vec![loaded()], DayState::Ready, &[]).after(Some(&first)).warnings, Vec::<String>::new());
    }

    #[test]
    fn e2_a_refused_file_is_forgotten_when_the_one_in_use_is_back() {
        let file = |outcome| FileReport::new(Input::Funds, Some("funds.csv"), outcome, vec![]);
        let refused = report(vec![file(Outcome::Refused)], DayState::Ready, &[]);
        let back = report(vec![file(Outcome::Unchanged)], DayState::Ready, &[]).after(Some(&refused));
        assert_eq!(back.files[0].outcome, Outcome::Unchanged);
    }

    #[test]
    fn r5_what_a_day_misses_is_named_once() {
        let files = vec![
            FileReport::new(Input::Contracts(Segment::NseFo), None, Outcome::Missing, vec![]),
            FileReport::new(Input::Opening, None, Outcome::Missing, vec![]),
            FileReport::new(Input::BanList, None, Outcome::Missing, vec![]),
            FileReport::new(
                Input::Funds,
                Some("funds.csv"),
                Outcome::Refused,
                vec!["no line of it can be used".into()],
            ),
            FileReport::new(Input::Clients, Some("clients.csv"), Outcome::Unchanged, vec![]),
        ];
        let report = report(files, DayState::NotReady, &["its contracts are missing"]);
        let expected = [
            "Funds refused: no line of it can be used (funds.csv)",
            "NSE F&O: its contracts are missing",
            "no file for: Opening positions, Stocks in the ban period",
        ];
        assert_eq!(report.lacks(), expected);
        assert_eq!(report.in_one_line(), "refused: Funds; not ready: NSE F&O");
        assert!(!report.is_good());
    }

    #[test]
    fn a_stored_report_is_read_back_as_it_was() {
        let file = FileReport::new(Input::Funds, Some("f"), Outcome::Loaded { lines: 2, loaded: 1 }, vec!["n".into()]);
        let report = report(vec![file], DayState::ReadyWithGaps, &["a gap"]);
        let text = serde_json::to_string(&report).unwrap();
        assert_eq!(serde_json::from_str::<Report>(&text).unwrap(), report);
    }
}
