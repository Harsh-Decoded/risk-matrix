//! The highest margin of each client since the start of the day, as the clearing corporations look for it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use jiff::Timestamp;
use kernel::Segment;
use rust_decimal::Decimal;

use crate::domain::basis::Basis;
use crate::domain::margin::Margin;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PeakOf {
    /// All segments of the client together, which is less than the sum of their peaks when those were at other times.
    Everything,
    Segment(Segment),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peak {
    pub margin: Decimal,
    pub at: Timestamp,
    /// False when something was missing at that moment, so the margin was too low.
    pub is_complete: bool,
    /// The SPAN file that a segment's margin was calculated with.
    pub file: Option<Arc<str>>,
}

#[derive(Debug, Default)]
struct ClientPeaks {
    peaks: BTreeMap<PeakOf, Peak>,
    /// Whether the margin at the start of the day is in it.
    has_start: bool,
}

/// A client with their peaks, as they are kept.
pub type SavedPeaks = (Arc<str>, Vec<(PeakOf, Peak)>);

/// The peaks of one day.
#[derive(Debug, Default)]
pub struct Peaks {
    clients: HashMap<Arc<str>, ClientPeaks>,
    unsaved: HashSet<Arc<str>>,
}

impl Peaks {
    /// Goes on from what was kept before the program started again.
    pub fn resume(saved: impl IntoIterator<Item = SavedPeaks>) -> Self {
        let clients = saved.into_iter().map(|(client, peaks)| {
            let peaks = peaks.into_iter().collect();
            (client, ClientPeaks { peaks, has_start: true })
        });
        Self { clients: clients.collect(), unsaved: HashSet::new() }
    }

    /// Whether the margin of the positions that a client brought into the day still has to be shown to `see_start`.
    pub fn needs_start(&self, client: &str) -> bool {
        self.clients.get(client).is_none_or(|c| !c.has_start)
    }

    pub fn see_start(&mut self, client: &Arc<str>, basis: &Basis, margin: &Margin, is_complete: bool, at: Timestamp) {
        self.see(client, basis, margin, is_complete, at);
        self.clients.entry(Arc::clone(client)).or_default().has_start = true;
    }

    /// `is_complete` says whether the positions are. An equal margin later in the day changes nothing.
    pub fn see(&mut self, client: &Arc<str>, basis: &Basis, margin: &Margin, is_complete: bool, at: Timestamp) {
        let is_complete = is_complete && margin.missing.is_empty();
        let known = self.clients.entry(Arc::clone(client)).or_default();
        let mut has_risen = false;
        let mut total = Decimal::ZERO;
        for segment in &margin.segments {
            let margin = segment.parts().total();
            total += margin;
            let of = PeakOf::Segment(segment.segment);
            has_risen |= raise(&mut known.peaks, of, margin, || Peak {
                margin,
                at,
                is_complete,
                file: basis.segments[&segment.segment].file.as_ref().map(|f| Arc::clone(&f.name)),
            });
        }
        let everything = || Peak { margin: total, at, is_complete, file: None };
        has_risen |= raise(&mut known.peaks, PeakOf::Everything, total, everything);
        if has_risen {
            self.unsaved.insert(Arc::clone(client));
        }
    }

    /// Forgets a client's peaks, because they came from positions that were wrong.
    pub fn start_again(&mut self, client: &Arc<str>) {
        if self.clients.remove(client).is_some() {
            self.unsaved.insert(Arc::clone(client));
        }
    }

    /// Forgets the peaks of a segment that were calculated with another file than its first one of the day: with the
    /// file of the day before, while the first one had not come.
    pub fn keep_only_those_of(&mut self, basis: &Basis) {
        for (client, known) in &mut self.clients {
            let before = known.peaks.len();
            known.peaks.retain(|of, peak| match of {
                PeakOf::Everything => true,
                PeakOf::Segment(segment) => {
                    let file = basis.segments.get(segment).and_then(|s| s.file.as_ref());
                    file.map(|f| &f.name) == peak.file.as_ref()
                }
            });
            if known.peaks.len() < before {
                known.peaks.remove(&PeakOf::Everything);
                known.has_start = false;
                self.unsaved.insert(Arc::clone(client));
            }
        }
    }

    pub fn of(&self, client: &str, of: PeakOf) -> Option<&Peak> {
        self.clients.get(client)?.peaks.get(&of)
    }

    /// The clients whose peaks changed since the last call. One without peaks has lost them.
    pub fn take_unsaved(&mut self) -> Vec<SavedPeaks> {
        let peaks = |client: &Arc<str>| {
            let known = self.clients.get(client).map(|c| &c.peaks);
            known.into_iter().flatten().map(|(of, peak)| (*of, peak.clone())).collect()
        };
        let out = self.unsaved.iter().map(|client| (Arc::clone(client), peaks(client))).collect();
        self.unsaved.clear();
        out
    }

    /// Takes back clients that could not be saved.
    pub fn not_saved(&mut self, clients: impl IntoIterator<Item = Arc<str>>) {
        self.unsaved.extend(clients);
    }
}

fn raise(peaks: &mut BTreeMap<PeakOf, Peak>, of: PeakOf, margin: Decimal, peak: impl FnOnce() -> Peak) -> bool {
    let is_higher = margin > peaks.get(&of).map_or(Decimal::ZERO, |p| p.margin);
    if is_higher {
        peaks.insert(of, peak());
    }
    is_higher
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::basis::On;
    use crate::domain::made_up::*;
    use crate::domain::margin::margin;

    const FO: PeakOf = PeakOf::Segment(Segment::NseFo);

    struct Desk {
        basis: Basis,
        future: i64,
        oil: i64,
        client: Arc<str>,
        peaks: Peaks,
    }

    impl Desk {
        fn new() -> Self {
            let mut day = Day::new(MONDAY);
            let future = day.future(Segment::NseFo, "ALPHA", JAN);
            let oil = day.commodity("OIL", JAN, dec!(1), dec!(100));
            Self { basis: day.basis(), future, oil, client: "C1".into(), peaks: Peaks::default() }
        }

        fn margin(&self, positions: &[(i64, i64)]) -> Margin {
            margin(&self.basis, On::Today, positions.iter().copied(), &NoPrices)
        }

        fn see(&mut self, positions: &[(i64, i64)], minute: i64) -> Decimal {
            let margin = self.margin(positions);
            self.peaks.see(&self.client, &self.basis, &margin, true, at(minute));
            margin.total()
        }

        fn peak(&self, of: PeakOf) -> Option<(Decimal, Timestamp)> {
            self.peaks.of(&self.client, of).map(|p| (p.margin, p.at))
        }
    }

    fn at(minute: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap() + minute.minutes()
    }

    #[test]
    fn r12_the_peak_is_the_highest_margin_with_its_time() {
        let mut desk = Desk::new();
        desk.see(&[(desk.future, 100)], 0);
        let high = desk.see(&[(desk.future, 300)], 1);
        desk.see(&[(desk.future, 300)], 2);
        desk.see(&[(desk.future, 200)], 3);
        assert_eq!(desk.peak(FO), Some((high, at(1))));
        assert_eq!(desk.peak(PeakOf::Everything), Some((high, at(1))));
    }

    #[test]
    fn r12_the_peak_of_everything_is_at_one_moment() {
        let mut desk = Desk::new();
        let future = desk.see(&[(desk.future, 100)], 0);
        let oil = desk.see(&[(desk.oil, 5)], 1);
        assert_eq!(desk.peak(FO), Some((future, at(0))));
        assert_eq!(desk.peak(PeakOf::Segment(Segment::Mcx)), Some((oil, at(1))));
        let highest = if oil > future { (oil, at(1)) } else { (future, at(0)) };
        assert_eq!(desk.peak(PeakOf::Everything), Some(highest));
    }

    #[test]
    fn r12_the_start_of_the_day_counts_also_when_the_program_starts_later() {
        let mut desk = Desk::new();
        assert!(desk.peaks.needs_start("C1"));
        desk.see(&[(desk.future, 100)], 60);
        assert!(desk.peaks.needs_start("C1"), "only later moments were seen");
        let start = desk.margin(&[(desk.future, 500)]);
        desk.peaks.see_start(&desk.client, &desk.basis, &start, true, at(0));
        assert!(!desk.peaks.needs_start("C1"));
        assert_eq!(desk.peak(FO), Some((start.total(), at(0))));
    }

    #[test]
    fn r12_a_corrected_opening_position_starts_the_peak_again() {
        let mut desk = Desk::new();
        desk.see(&[(desk.future, 500)], 0);
        desk.peaks.take_unsaved();
        desk.peaks.start_again(&desk.client);
        assert_eq!((desk.peak(FO), desk.peaks.needs_start("C1")), (None, true));
        assert_eq!(desk.peaks.take_unsaved(), [(desk.client.clone(), vec![])], "the kept peaks go too");
        let lower = desk.see(&[(desk.future, 100)], 1);
        assert_eq!(desk.peak(FO), Some((lower, at(1))));
    }

    #[test]
    fn r15_a_peak_with_the_file_of_the_day_before_is_forgotten_when_the_first_file_comes() {
        let mut desk = Desk::new();
        let both = [(desk.future, 500), (desk.oil, 5)];
        desk.see(&both, 0);
        let start = desk.margin(&both);
        desk.peaks.see_start(&desk.client, &desk.basis, &start, true, at(0));
        desk.peaks.keep_only_those_of(&desk.basis);
        assert!(!desk.peaks.needs_start("C1"), "nothing has changed");

        let file = desk.basis.segments.get_mut(&Segment::NseFo).unwrap().file.as_mut().unwrap();
        file.name = "the first of the day".into();
        desk.peaks.keep_only_those_of(&desk.basis);
        assert_eq!((desk.peak(FO), desk.peak(PeakOf::Everything)), (None, None));
        assert!(desk.peak(PeakOf::Segment(Segment::Mcx)).is_some(), "the other segment has the same file as before");
        assert!(desk.peaks.needs_start("C1"));
        desk.see(&both, 1);
        let peak = desk.peaks.of("C1", FO).unwrap();
        assert_eq!(peak.file.as_deref(), Some("the first of the day"));
    }

    #[test]
    fn e5_a_peak_of_incomplete_positions_says_so() {
        let mut desk = Desk::new();
        let some = desk.margin(&[(desk.future, 100)]);
        desk.peaks.see(&desk.client, &desk.basis, &some, false, at(0));
        assert!(!desk.peaks.of("C1", FO).unwrap().is_complete);
        let unknown = desk.margin(&[(desk.future, 200), (999, 1)]);
        desk.peaks.see(&desk.client, &desk.basis, &unknown, true, at(1));
        assert!(!desk.peaks.of("C1", FO).unwrap().is_complete);
        desk.see(&[(desk.future, 300)], 2);
        assert!(desk.peaks.of("C1", FO).unwrap().is_complete);
    }

    #[test]
    fn e6_peaks_go_on_from_the_saved_copy() {
        let mut desk = Desk::new();
        let high = desk.see(&[(desk.future, 500)], 0);
        let saved = desk.peaks.take_unsaved();
        assert!(desk.peaks.take_unsaved().is_empty());
        desk.peaks.not_saved(saved.iter().map(|(client, _)| Arc::clone(client)));
        assert_eq!(desk.peaks.take_unsaved(), saved, "a failed save is tried again");

        desk.peaks = Peaks::resume(saved);
        assert!(!desk.peaks.needs_start("C1"));
        desk.see(&[(desk.future, 100)], 1);
        assert_eq!(desk.peak(FO), Some((high, at(0))));
        assert!(desk.peaks.take_unsaved().is_empty(), "nothing new to save");
    }
}
