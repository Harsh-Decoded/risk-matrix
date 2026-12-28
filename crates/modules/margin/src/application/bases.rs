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
use crate::domain::day_file::{FileKind, StoredFile, first_of_the_day, newest_first};
use crate::domain::exposure::Listed;
use crate::domain::rates::{CashRates, Rates, share_rates};
use crate::domain::risk_file::RiskFile;

/// A kind of file with the ones to use.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    kind: FileKind,
    day: Date,
    /// The first of them that can be read is used.
    newest: Vec<StoredFile>,
    /// One of them, for what is compared with the margin of the start of the day. SPAN files only: there is one set of
    /// rates. No other file takes its place, because the peaks of the day are measured by this one.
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
            let newest = newest_first(files, kind, previous, day);
            let is_span = matches!(kind, FileKind::Span(_));
            let first = first_of_the_day(&newest, day).filter(|_| is_span).cloned();
            Some(Choice { kind, day, newest: newest.into_iter().cloned().collect(), first })
        };
        Self(FileKind::ALL.into_iter().filter_map(choice).collect())
    }

    /// Reads the files and links them to the contracts. It takes seconds, so it needs a thread of its own.
    pub fn load(&self, folder: &Path, snapshot: Arc<Snapshot>) -> Bases {
        let mut rates = Rates::default();
        let mut risks: HashMap<(Segment, &str), RiskFile> = HashMap::new();
        let (mut in_use, mut unread) = (HashMap::new(), Vec::new());
        for Choice { kind, newest, first, .. } in &self.0 {
            for file in newest {
                if in_use.contains_key(kind) && first.as_ref() != Some(file) {
                    continue;
                }
                let bytes = day_files::read(folder, file).map_err(|e| FileProblem::Unreadable(e.to_string()));
                let result = match kind {
                    FileKind::Span(segment) => bytes
                        .and_then(|bytes| Ok(span_file::read(&bytes)?.file))
                        .map(|risk| drop(risks.insert((*segment, &file.hash), risk))),
                    _ => bytes.and_then(|bytes| add_rates(&mut rates, *kind, file.made_on, &bytes)),
                };
                match result {
                    Ok(()) => {
                        in_use.entry(*kind).or_insert_with(|| file.clone());
                    }
                    Err(problem) => unread.push((*kind, format!("{}: {problem}", file.name))),
                }
            }
        }

        let has_two = self.0.iter().any(|c| c.first.is_some() && c.first.as_ref() != in_use.get(&c.kind));
        let mut basis = |of_the_first: bool, is_last: bool| {
            let mut files = HashMap::new();
            for Choice { kind, day, first, .. } in &self.0 {
                let FileKind::Span(segment) = kind else { continue };
                let Some(file) = (if of_the_first { first.as_ref() } else { in_use.get(kind) }) else { continue };
                let key = (*segment, file.hash.as_str());
                let risks = if is_last { risks.remove(&key) } else { risks.get(&key).cloned() };
                let Some(risks) = risks else { continue };
                files.insert(*segment, (file_in_use(file, *day), risks));
            }
            Arc::new(Basis::new(&snapshot, files, &rates))
        };
        let newest = basis(false, !has_two);
        let first = if has_two { basis(true, true) } else { Arc::clone(&newest) };
        Bases { day: snapshot, newest, first, choices: self.clone(), in_use, unread }
    }
}

fn file_in_use(file: &StoredFile, day: Date) -> FileInUse {
    FileInUse {
        name: file.name.as_str().into(),
        hash: file.hash.as_str().into(),
        is_old: file.made_on != day,
        is_after_close: file.file.is_after_close(),
    }
}

/// `day` is the one that the file is made for.
fn add_rates(rates: &mut Rates, kind: FileKind, day: Date, bytes: &[u8]) -> Result<(), FileProblem> {
    fn good<T>(lines: Result<Lines<T>, FileProblem>) -> Result<Vec<T>, FileProblem> {
        lines.map(|l| l.good)
    }
    match kind {
        FileKind::Span(_) => {}
        FileKind::ShareExposure => {
            let lines = good(rate_files::share_exposure(bytes))?;
            rates.shares = share_rates(lines.into_iter().map(|l| (l.symbol, l.is_for_far_options, l.percent)));
        }
        FileKind::OptionExposure => {
            let lines = good(rate_files::option_exposure(bytes))?;
            rates.options = lines.into_iter().map(|(option, percent)| (option, Listed { percent, day })).collect();
        }
        FileKind::CurrencyExposure => {
            rates.currencies = good(rate_files::currency_exposure(bytes))?.into_iter().collect();
        }
        FileKind::CashRates => rates.cash = CashRates::new(rate_files::cash(bytes)?.1.good),
        FileKind::CommodityRates => {
            let lines = good(rate_files::commodity(bytes, day))?;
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
    /// The contracts and clients that the files were linked to.
    pub day: Arc<Snapshot>,
    /// For the live margin.
    pub newest: Arc<Basis>,
    /// For the peak and the end of the day.
    pub first: Arc<Basis>,
    choices: Choices,
    /// The newest file of each kind that could be read.
    in_use: HashMap<FileKind, StoredFile>,
    /// Stored files that could not be read, in words.
    unread: Vec<(FileKind, String)>,
}

impl Bases {
    /// Without files by name, for tests.
    #[cfg(test)]
    pub(crate) fn made_up(day: Arc<Snapshot>, basis: Basis) -> Self {
        let basis = Arc::new(basis);
        Self { day, newest: Arc::clone(&basis), first: basis, ..Self::default() }
    }

    /// Whether reading the files again could give more.
    pub fn has_unread_files(&self) -> bool {
        !self.unread.is_empty()
    }

    /// The state of every segment's margin files in words.
    pub fn checks(&self) -> Vec<Check> {
        Segment::ALL.into_iter().filter_map(|segment| self.check(segment)).collect()
    }

    fn check(&self, segment: Segment) -> Option<Check> {
        let (mut state, mut details) = (State::Ok, Vec::new());
        for Choice { kind, day, newest, first } in self.choices.0.iter().filter(|c| c.kind.segment() == segment) {
            let label = kind.label();
            let mut warn = |problem: String| {
                state = State::Warning;
                details.push(problem);
            };
            let is_unread = self.unread.iter().filter(|(of, _)| of == kind).map(|(_, p)| warn(p.clone())).count() > 0;
            if let Some(first) = first
                && first.made_on == *day
                && kind.first_edition().is_some_and(|edition| first.file.edition > edition)
            {
                warn(format!("{label}: the day's first file is missing, so the peak is measured by {}", first.name));
            }
            match self.in_use.get(kind) {
                None if is_unread => {}
                None if newest.is_empty() && kind.without_it().is_some() => details.push(format!("{label}: no file")),
                None => warn(format!("{label}: no file")),
                Some(file) if file.made_on != *day && !kind.is_of_the_evening_before() => {
                    warn(format!("{label}: none of {}, so {} is in use", in_words(*day), file.name));
                }
                Some(file) => match first {
                    Some(first) if first != file => {
                        details.push(format!("{}, for the peak {}", file.name, first.name));
                    }
                    _ => details.push(file.name.clone()),
                },
            }
        }
        if segment == Segment::BseFo {
            details.extend(self.newest.cross.unknown_indices());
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
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;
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
        let choices = choices(names);
        let in_use = choices.0.iter().filter_map(|c| Some((c.kind, c.newest.first()?.clone()))).collect();
        let bases = Bases { choices, in_use, ..Bases::default() };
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
    fn r15_a_day_without_its_first_file_is_a_warning() {
        let all = checks(&["nsccl.20270104.i03.spn", "nsccl.20270104.s.spn"]);
        let late = "NSE F&O SPAN: the day's first file is missing, so the peak is measured by nsccl.20270104.i03.spn; \
                    nsccl.20270104.s.spn, for the peak nsccl.20270104.i03.spn; ";
        assert!(all[1].0 == State::Warning && all[1].1.starts_with(late), "{all:?}");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named_and_the_rest_goes_on() {
        let bases = choices(&["nsccl.20270104.i01.spn"]).load(Path::new("/no such folder"), Arc::new(snapshot()));
        assert!(bases.newest.segments[&Segment::NseFo].file.is_none());
        let check = bases.checks().pop().unwrap();
        assert_eq!(check.state, State::Warning);
        assert!(check.detail.starts_with("nsccl.20270104.i01.spn: the file cannot be read"), "{}", check.detail);
        assert!(bases.has_unread_files());
    }

    #[test]
    fn e7_an_earlier_file_serves_while_the_newest_cannot_be_read() {
        let folder = std::env::temp_dir().join(format!("unread-margin-files-{}", std::process::id()));
        let day = folder.join(DAY.to_string());
        std::fs::create_dir_all(&day).unwrap();
        let names = ["nsccl.20270104.i01.spn", "nsccl.20270104.i02.spn", "nsccl.20270104.i03.spn"];
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(span_file::with_one_future("").as_bytes()).unwrap();
        let packed = packed.finish().unwrap();
        for name in &names[..2] {
            std::fs::write(day.join(format!("{name}.gz")), &packed).unwrap();
        }
        let bases = choices(&names).load(&folder, Arc::new(snapshot()));
        std::fs::remove_dir_all(&folder).unwrap();
        let file = |basis: &Basis| basis.segments[&Segment::NseFo].file.clone().unwrap().name;
        assert_eq!((&*file(&bases.newest), &*file(&bases.first)), (names[1], names[0]));
        let check = bases.checks().pop().unwrap();
        assert_eq!(check.state, State::Warning);
        assert!(check.detail.starts_with("nsccl.20270104.i03.spn: the file cannot be read"), "{}", check.detail);
        assert!(check.detail.contains("nsccl.20270104.i02.spn, for the peak nsccl.20270104.i01.spn"));
    }
}
