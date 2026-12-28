//! Makes what a day's margins follow from, out of the stored files of the day.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use jiff::civil::Date;
use kernel::{Check, Segment, State};
use reference::files::{FileProblem, Lines};
use reference::{Snapshot, in_words};
use sqlx::PgConnection;

use crate::adapters::{cross_files, day_files, rate_files, span_file};
use crate::domain::basis::{Basis, FileInUse};
use crate::domain::day_file::{FileKind, StoredFile, Which, choose};
use crate::domain::rates::{CashRates, Rates, share_rates};
use crate::domain::risk_file::RiskFile;

/// A kind of file with the ones to use.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    kind: FileKind,
    day: Date,
    newest: Option<StoredFile>,
    /// For what is compared with the margin of the start of the day. SPAN files only: there is one set of rates.
    first: Option<StoredFile>,
}

/// The files that the margins of a day are calculated with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices(Vec<Choice>);

impl Choices {
    pub async fn read(db: &mut PgConnection, snapshot: &Snapshot) -> Result<Self, sqlx::Error> {
        let days = snapshot.days.iter().map(|(s, d)| (snapshot.calendar.previous_trading_day(*s, d.date), d.date));
        let (Some(first), Some(last)) = (days.clone().map(|d| d.0).min(), days.map(|d| d.1).max()) else {
            return Ok(Self::default());
        };
        Ok(Self::new(snapshot, &day_files::stored(db, first, last).await?))
    }

    fn new(snapshot: &Snapshot, files: &[StoredFile]) -> Self {
        let choice = |kind: FileKind| {
            let day = snapshot.days.get(&kind.segment())?.date;
            let previous = snapshot.calendar.previous_trading_day(kind.segment(), day);
            let file = |which| choose(files, kind, previous, day, which).cloned();
            let first = if matches!(kind, FileKind::Span(_)) { file(Which::First) } else { None };
            Some(Choice { kind, day, newest: file(Which::Newest), first })
        };
        Self(FileKind::ALL.into_iter().filter_map(choice).collect())
    }

    /// Reads the files and links them to the contracts. It takes seconds, so it needs a thread of its own.
    pub fn load(&self, folder: &Path, snapshot: &Snapshot) -> Bases {
        let mut problems = HashMap::new();
        let mut rates = Rates::default();
        let mut risks: HashMap<(Segment, &str), RiskFile> = HashMap::new();
        for choice in &self.0 {
            // the two are often the same file
            let first = choice.first.as_ref().filter(|f| Some(*f) != choice.newest.as_ref());
            for file in choice.newest.iter().chain(first) {
                let result = match choice.kind {
                    FileKind::Span(segment) => bytes_of(folder, file)
                        .and_then(|bytes| Ok(span_file::read(&bytes)?.file))
                        .map(|risk| drop(risks.insert((segment, &file.hash), risk))),
                    kind => bytes_of(folder, file).and_then(|bytes| add_rates(&mut rates, kind, &bytes)),
                };
                if let Err(problem) = result {
                    problems.insert(choice.kind, format!("{}: {problem}", file.name));
                }
            }
        }

        let has_two = self.0.iter().any(|c| matches!(c.kind, FileKind::Span(_)) && c.newest != c.first);
        let mut basis = |which: Which, is_last: bool| {
            let mut files = HashMap::new();
            for choice in &self.0 {
                let FileKind::Span(segment) = choice.kind else { continue };
                let file = if which == Which::First { &choice.first } else { &choice.newest };
                let Some(file) = file else { continue };
                let key = (segment, file.hash.as_str());
                let risks = if is_last { risks.remove(&key) } else { risks.get(&key).cloned() };
                let Some(risks) = risks else { continue };
                files.insert(segment, (in_use(file, choice.day), risks));
            }
            Arc::new(Basis::new(snapshot, files, &rates))
        };
        let newest = basis(Which::Newest, !has_two);
        let first = if has_two { basis(Which::First, true) } else { Arc::clone(&newest) };
        Bases { newest, first, choices: self.clone(), problems }
    }
}

fn bytes_of(folder: &Path, file: &StoredFile) -> Result<Vec<u8>, FileProblem> {
    day_files::read(folder, file).map_err(|e| FileProblem::Unreadable(e.to_string()))
}

fn in_use(file: &StoredFile, day: Date) -> FileInUse {
    FileInUse {
        name: file.name.as_str().into(),
        is_old: file.made_on != day,
        is_after_close: file.file.is_after_close(),
    }
}

fn add_rates(rates: &mut Rates, kind: FileKind, bytes: &[u8]) -> Result<(), FileProblem> {
    fn good<T>(lines: Result<Lines<T>, FileProblem>) -> Result<Vec<T>, FileProblem> {
        lines.map(|l| l.good)
    }
    match kind {
        FileKind::Span(_) => {}
        FileKind::ShareExposure => {
            let lines = good(rate_files::share_exposure(bytes))?;
            rates.shares = share_rates(lines.into_iter().map(|l| (l.symbol, l.is_for_far_options, l.percent)));
        }
        FileKind::OptionExposure => rates.options = good(rate_files::option_exposure(bytes))?.into_iter().collect(),
        FileKind::CurrencyExposure => {
            rates.currencies = good(rate_files::currency_exposure(bytes))?.into_iter().collect();
        }
        FileKind::CashRates => rates.cash = CashRates::new(good(rate_files::cash(bytes))?),
        FileKind::CommodityRates => {
            let lines = good(rate_files::commodity(bytes))?;
            rates.commodities = lines.into_iter().map(|l| ((l.symbol, l.expiry), l.rate)).collect();
        }
        FileKind::IndexShares => rates.baskets = cross_files::baskets(bytes)?.1.good,
        FileKind::IndexPairs => rates.pairs = cross_files::pairs(bytes)?.1.good,
    }
    Ok(())
}

/// A day that margins can be calculated for.
#[derive(Debug, Clone, Default)]
pub struct Bases {
    /// For the live margin.
    pub newest: Arc<Basis>,
    /// For the peak and the end of the day.
    pub first: Arc<Basis>,
    choices: Choices,
    problems: HashMap<FileKind, String>,
}

impl Bases {
    pub fn choices(&self) -> &Choices {
        &self.choices
    }

    /// The state of every segment's margin files in words.
    pub fn checks(&self) -> Vec<Check> {
        Segment::ALL.into_iter().filter_map(|segment| self.check(segment)).collect()
    }

    fn check(&self, segment: Segment) -> Option<Check> {
        let (mut state, mut details) = (State::Ok, Vec::new());
        for choice in self.choices.0.iter().filter(|c| c.kind.segment() == segment) {
            let label = choice.kind.label();
            let (is_fine, detail) = match (self.problems.get(&choice.kind), &choice.newest) {
                (Some(problem), _) => (false, problem.clone()),
                (None, None) => (choice.kind.without_it().is_some(), format!("{label}: no file")),
                (None, Some(file)) if file.made_on != choice.day && !choice.kind.is_of_the_evening_before() => {
                    (false, format!("{label}: none of {}, so {} is in use", in_words(choice.day), file.name))
                }
                (None, Some(file)) => match (&choice.kind, &choice.first) {
                    (FileKind::Span(_), Some(first)) if first != file => {
                        (true, format!("{}, for the peak {}", file.name, first.name))
                    }
                    _ => (true, file.name.clone()),
                },
            };
            if !is_fine {
                state = State::Warning;
            }
            details.push(detail);
        }
        if segment == Segment::BseFo {
            for problem in self.newest.cross.problems() {
                state = State::Warning;
                details.push(problem);
            }
        }
        (!details.is_empty()).then(|| Check::new(format!("{segment} margin files"), state, details.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{DayState, SegmentDay};

    use super::*;
    use crate::domain::day_file::recognise;

    const DAY: Date = date(2027, 1, 4);

    fn snapshot() -> Snapshot {
        let day = |segment| (segment, SegmentDay::new(DAY, DayState::Ready, vec![]));
        Snapshot { days: HashMap::from([day(Segment::NseCash), day(Segment::NseFo)]), ..Snapshot::default() }
    }

    fn choices(names: &[&str]) -> Choices {
        let file = |name: &&str| {
            let (file, made_on) = recognise(name).unwrap();
            StoredFile { file, made_on, name: name.to_string(), hash: name.to_string() }
        };
        Choices::new(&snapshot(), &names.iter().map(file).collect::<Vec<_>>())
    }

    fn checks(names: &[&str]) -> Vec<(State, String)> {
        let bases = Bases { choices: choices(names), ..Bases::default() };
        bases.checks().into_iter().map(|c| (c.state, c.detail)).collect()
    }

    #[test]
    fn r14_the_files_in_use_are_named() {
        let names = ["nsccl.20270104.i01.spn", "nsccl.20270104.i03.spn", "ael_04012027.csv", "C_VAR1_04012027_2.DAT"];
        let fo = "nsccl.20270104.i03.spn, for the peak nsccl.20270104.i01.spn; ael_04012027.csv; \
                  Option exposure rates: no file";
        assert_eq!(checks(&names), [(State::Ok, "C_VAR1_04012027_2.DAT".into()), (State::Ok, fo.into())]);
    }

    #[test]
    fn e1_a_file_of_the_day_before_or_none_is_a_warning() {
        let all = checks(&["nsccl.20270101.s.spn"]);
        assert_eq!(all[0], (State::Warning, "Cash margin rates: no file".into()));
        let old = "NSE F&O SPAN: none of 04 Jan 2027, so nsccl.20270101.s.spn is in use";
        assert!(all[1].0 == State::Warning && all[1].1.starts_with(old), "{all:?}");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named_and_the_rest_goes_on() {
        let bases = choices(&["nsccl.20270104.i01.spn"]).load(Path::new("/no such folder"), &snapshot());
        assert!(bases.newest.segments[&Segment::NseFo].file.is_none());
        let check = bases.checks().pop().unwrap();
        assert_eq!(check.state, State::Warning);
        assert!(check.detail.starts_with("nsccl.20270104.i01.spn: the file cannot be read"), "{}", check.detail);
    }
}
