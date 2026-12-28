//! What became of a load, in words.

use std::fmt;

use jiff::civil::Date;
use kernel::Segment;
use reference::{DayState, in_words};

use crate::domain::input::Input;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    pub input: Input,
    pub file_name: Option<String>,
    pub outcome: Outcome,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentReport {
    pub segment: Segment,
    pub state: DayState,
    /// Why it is closed, or what is missing.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
            Outcome::Missing | Outcome::Waiting => f.input != Input::Opening,
            Outcome::Loaded { .. } | Outcome::Unchanged => true,
        };
        self.segments.iter().all(|s| s.state != DayState::NotReady) && self.files.iter().all(is_good)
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
            write!(f, "  {:<28}", file.input.label())?;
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
            for note in &file.notes {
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
            files: vec![FileReport { input: Input::Holidays, file_name: None, outcome, notes: vec![] }],
            unused: vec![],
            warnings: vec![],
        };
        assert!(report(DayState::ReadyWithGaps, Outcome::Missing).is_good());
        assert!(!report(DayState::NotReady, Outcome::Unchanged).is_good());
        assert!(!report(DayState::Ready, Outcome::Refused).is_good());
    }
}
