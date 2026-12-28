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
    /// False when something was missing at that moment or at a later one, so the highest margin may be too low.
    pub is_complete: bool,
    /// The SPAN file that a segment's margin was calculated with, and what tells its content apart.
    pub file: Option<Arc<str>>,
    pub file_hash: Option<Arc<str>>,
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
    /// Whether trades of somebody unknown are missing now.
    are_all_in_doubt: bool,
}

impl Peaks {
    /// Goes on from what was kept before the program started again.
    pub fn resume(saved: impl IntoIterator<Item = SavedPeaks>) -> Self {
        let clients = saved.into_iter().map(|(client, peaks)| {
            let peaks = peaks.into_iter().collect();
            (client, ClientPeaks { peaks, has_start: true })
        });
        Self { clients: clients.collect(), ..Self::default() }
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
        let known = self.clients.entry(Arc::clone(client)).or_default();
        let mut is_new = false;
        let mut total = Decimal::ZERO;
        for part in &margin.segments {
            let of_segment = part.parts().total();
            total += of_segment;
            let is_complete = is_complete && margin.is_complete_in(part.segment, basis);
            let file = basis.segments[&part.segment].file.as_ref();
            is_new |= raise(&mut known.peaks, PeakOf::Segment(part.segment), of_segment, is_complete, || Peak {
                margin: of_segment,
                at,
                is_complete,
                file: file.map(|f| Arc::clone(&f.name)),
                file_hash: file.map(|f| Arc::clone(&f.hash)),
            });
        }
        let is_complete = is_complete && margin.missing.is_empty();
        let everything = || Peak { margin: total, at, is_complete, file: None, file_hash: None };
        is_new |= raise(&mut known.peaks, PeakOf::Everything, total, is_complete, everything);
        if is_new {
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
    /// file of the day before, while the first one had not come, or with a content that was corrected since. A segment
    /// whose file cannot be read now keeps its peaks. `start` is when the day's trading starts.
    pub fn keep_only_those_of(&mut self, basis: &Basis, start: Timestamp) {
        for (client, known) in &mut self.clients {
            let is_of_its_file = |of: &PeakOf, peak: &Peak| match of {
                PeakOf::Everything => true,
                PeakOf::Segment(segment) => {
                    let file = basis.segments.get(segment).and_then(|s| s.file.as_ref());
                    file.is_none_or(|f| Some(&f.hash) == peak.file_hash.as_ref())
                }
            };
            if known.peaks.iter().all(|(of, peak)| is_of_its_file(of, peak)) {
                continue;
            }
            // until trading starts nothing has happened that the start of the day does not show again
            if known.peaks.values().all(|p| p.at <= start) {
                known.peaks.clear();
            } else {
                known.peaks.retain(|of, peak| *of != PeakOf::Everything && is_of_its_file(of, peak));
                // all segments together came to at least as much as each of them
                if let Some(highest) = known.peaks.values().max_by_key(|p| p.margin) {
                    let least = Peak { is_complete: false, file: None, file_hash: None, ..highest.clone() };
                    known.peaks.insert(PeakOf::Everything, least);
                }
            }
            known.has_start = false;
            self.unsaved.insert(Arc::clone(client));
        }
    }

    pub fn of(&self, client: &str, of: PeakOf) -> Option<&Peak> {
        self.clients.get(client)?.peaks.get(&of)
    }

    /// The peaks of a client as they are to be shown and kept.
    pub fn all_of(&self, client: &str) -> Vec<(PeakOf, Peak)> {
        let known = self.clients.get(client).map(|c| &c.peaks).into_iter().flatten();
        let as_known_now = |p: &Peak| Peak { is_complete: p.is_complete && !self.are_all_in_doubt, ..p.clone() };
        known.map(|(of, peak)| (*of, as_known_now(peak))).collect()
    }

    /// While trades are missing, every peak is in doubt. That ends when they have come, because the margins that follow
    /// from them are then seen too.
    pub fn doubt_all(&mut self, are_missing: bool) {
        if self.are_all_in_doubt != are_missing {
            self.are_all_in_doubt = are_missing;
            self.unsaved.extend(self.clients.keys().cloned());
        }
    }

    /// The clients whose peaks changed since the last call. One without peaks has lost them.
    pub fn take_unsaved(&mut self) -> Vec<SavedPeaks> {
        let out = self.unsaved.iter().map(|client| (Arc::clone(client), self.all_of(client))).collect();
        self.unsaved.clear();
        out
    }

    /// Takes back clients that could not be saved.
    pub fn not_saved(&mut self, clients: impl IntoIterator<Item = Arc<str>>) {
        self.unsaved.extend(clients);
    }
}

/// Says whether a margin changes what is known of the peak. One that is too low because something is missing puts the
/// peak in doubt, also when it does not come near it.
fn raise(
    peaks: &mut BTreeMap<PeakOf, Peak>,
    of: PeakOf,
    margin: Decimal,
    is_complete: bool,
    peak: impl FnOnce() -> Peak,
) -> bool {
    match peaks.get_mut(&of) {
        Some(known) if margin <= known.margin => {
            let is_in_doubt_now = known.is_complete && !is_complete;
            known.is_complete &= is_complete;
            return is_in_doubt_now;
        }
        None if margin <= Decimal::ZERO && is_complete => return false,
        _ => {}
    }
    peaks.insert(of, peak());
    true
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::basis::{FileInUse, On};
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

        fn first_file(&mut self, hash: &str) {
            let file = &mut self.basis.segments.get_mut(&Segment::NseFo).unwrap().file;
            file.as_mut().unwrap().hash = hash.into();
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
        desk.peaks.keep_only_those_of(&desk.basis, at(-1));
        assert!(!desk.peaks.needs_start("C1"), "nothing has changed");

        desk.first_file("the first of the day");
        desk.peaks.keep_only_those_of(&desk.basis, at(-1));
        assert_eq!(desk.peak(FO), None);
        let oil = desk.peak(PeakOf::Segment(Segment::Mcx));
        assert!(oil.is_some(), "the other segment has the same file as before");
        assert_eq!(desk.peak(PeakOf::Everything), oil, "together it was no less");
        assert!(!desk.peaks.of("C1", PeakOf::Everything).unwrap().is_complete);
        assert!(desk.peaks.needs_start("C1"));
        desk.see(&both, 1);
        let peak = desk.peaks.of("C1", FO).unwrap();
        assert_eq!(peak.file_hash.as_deref(), Some("the first of the day"));
        assert!(desk.peaks.of("C1", PeakOf::Everything).unwrap().is_complete);
    }

    #[test]
    fn r15_before_trading_starts_a_new_file_starts_all_peaks_again() {
        let mut desk = Desk::new();
        desk.see(&[(desk.future, 500), (desk.oil, 5)], 0);
        desk.first_file("the first of the day");
        desk.peaks.keep_only_those_of(&desk.basis, at(60));
        assert_eq!(desk.peaks.take_unsaved().last().unwrap().1, [], "nothing had happened yet");
        assert!(desk.peaks.needs_start("C1"));
    }

    #[test]
    fn e7_peaks_stay_while_their_file_cannot_be_read() {
        let mut desk = Desk::new();
        desk.see(&[(desk.future, 500)], 5);
        let peak = desk.peak(FO);
        let file = &mut desk.basis.segments.get_mut(&Segment::NseFo).unwrap().file;
        let same_content = FileInUse { name: "another name".into(), ..file.take().unwrap() };
        desk.peaks.keep_only_those_of(&desk.basis, at(0));
        assert!(peak.is_some() && desk.peak(FO) == peak);
        desk.basis.segments.get_mut(&Segment::NseFo).unwrap().file = Some(same_content);
        desk.peaks.keep_only_those_of(&desk.basis, at(0));
        assert_eq!(desk.peak(FO), peak, "it is the content that counts");
    }

    #[test]
    fn e5_a_peak_is_in_doubt_once_something_is_missing_also_when_it_does_not_rise() {
        let mut desk = Desk::new();
        desk.see(&[(desk.future, 500), (desk.oil, 5)], 0);
        desk.peaks.take_unsaved();
        desk.basis = {
            let mut day = Day::new(MONDAY);
            day.future(Segment::NseFo, "ALPHA", JAN);
            let oil = day.commodity("OIL", JAN, dec!(1), dec!(100));
            day.leave_out_of_the_file(oil);
            day.basis()
        };
        desk.see(&[(desk.future, 100), (desk.oil, 50)], 1);
        let is_complete = |of| desk.peaks.of("C1", of).unwrap().is_complete;
        assert!(is_complete(FO), "nothing is missing there");
        assert!(!is_complete(PeakOf::Segment(Segment::Mcx)) && !is_complete(PeakOf::Everything));
        assert_eq!(desk.peaks.take_unsaved().len(), 1);
        desk.see(&[(desk.future, 100), (desk.oil, 50)], 2);
        assert!(desk.peaks.take_unsaved().is_empty(), "it is said once");

        desk.client = "C2".into();
        desk.see(&[(999, 1)], 3);
        let nothing_known = desk.peaks.of("C2", PeakOf::Everything).unwrap();
        assert_eq!((nothing_known.margin, nothing_known.is_complete), (dec!(0), false));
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
