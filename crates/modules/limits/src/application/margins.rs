//! The margins that the checks go by, and how far they can be trusted.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use margin::{ClientMargin, Margins, Peak, PeakOf, trading_day};
use rust_decimal::Decimal;

use crate::domain::client::MarginInUse;

/// Margins are calculated twice a second. When that fails the last ones stay, but prices go on.
const OLD_AFTER: SignedDuration = SignedDuration::from_secs(60);

#[derive(Clone, Default)]
pub struct MarginsInUse {
    /// `None` when there are none of the day of the positions.
    margins: Option<Arc<Margins>>,
    /// False when they are old, or when nobody knows whose trades are missing in them.
    are_sure: bool,
}

impl MarginsInUse {
    pub fn new(newest: Option<Arc<Margins>>, day: Date, now: Timestamp) -> Self {
        let margins = newest.filter(|m| trading_day(&m.day) == Some(day));
        let is_sure = |m: &Arc<Margins>| m.missing_sources.is_empty() && now.duration_since(m.at) < OLD_AFTER;
        Self { are_sure: margins.as_ref().is_some_and(is_sure), margins }
    }

    fn of(&self, client: &str) -> Option<&Arc<ClientMargin>> {
        self.margins.as_ref()?.clients.get(client)
    }

    /// `None` when it is not known. A client without positions needs no margin.
    pub fn of_client(&self, client: &str, has_positions: bool) -> Option<MarginInUse> {
        self.margins.as_ref()?;
        match self.of(client) {
            Some(margin) => {
                let is_complete = self.are_sure && margin.is_complete();
                Some(MarginInUse { total: margin.now.total(), is_complete })
            }
            None => (!has_positions).then(MarginInUse::none),
        }
    }

    /// The highest of the day up to now.
    pub fn peak_of(&self, client: &str, has_positions: bool) -> Option<MarginInUse> {
        self.margins.as_ref()?;
        match self.peaks(client).iter().find(|(of, _)| *of == PeakOf::Everything) {
            Some((_, peak)) => Some(MarginInUse { total: peak.margin, is_complete: self.are_sure && peak.is_complete }),
            // a peak is kept from the first margin above zero
            None => self.of_client(client, has_positions).filter(|margin| margin.total.is_zero()),
        }
    }

    /// What each underlying needs in all segments together. `None` when nothing is known of the client.
    pub fn by_underlying(&self, client: &str) -> Option<BTreeMap<i64, Decimal>> {
        let mut out = BTreeMap::new();
        for margin in self.of(client)?.now.segments.iter().flat_map(|s| &s.underlyings) {
            *out.entry(margin.underlying).or_default() += margin.parts.total();
        }
        Some(out)
    }

    /// Whether what is known of all clients is of another kind than `before`.
    pub fn differ_for_everybody(&self, before: &Self) -> bool {
        (self.margins.is_some(), self.are_sure) != (before.margins.is_some(), before.are_sure)
    }

    pub fn differ_for(&self, client: &str, before: &Self) -> bool {
        let is_other = match (self.of(client), before.of(client)) {
            (Some(now), Some(before)) => !Arc::ptr_eq(now, before),
            (now, before) => now.is_some() != before.is_some(),
        };
        is_other || self.peaks(client) != before.peaks(client)
    }

    fn peaks(&self, client: &str) -> &[(PeakOf, Peak)] {
        self.margins.as_ref().and_then(|m| m.peaks.get(client)).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::civil::date;
    use kernel::{Segment, ist};
    use margin::Choices;
    use reference::{DayState, SegmentDay, Snapshot};
    use rust_decimal::Decimal;

    use super::*;

    const DAY: Date = date(2026, 12, 29);

    fn margins(clients: &[(&str, &Arc<ClientMargin>)], missing_sources: Vec<String>) -> Option<Arc<Margins>> {
        let days = [(Segment::NseFo, SegmentDay::new(DAY, DayState::Ready, vec![]))].into();
        let day = Arc::new(Snapshot { days, ..Snapshot::default() });
        Some(Arc::new(Margins {
            bases: Arc::new(Choices::default().load(Path::new(""), Arc::clone(&day))),
            day,
            at: ist::at(DAY, 10, 0),
            missing_sources,
            clients: clients.iter().map(|(code, margin)| (Arc::from(*code), Arc::clone(margin))).collect(),
            accounts: Default::default(),
            peaks: Default::default(),
        }))
    }

    #[test]
    fn e3_old_margins_and_those_with_missing_trades_are_not_sure() {
        let whole = Arc::new(ClientMargin { has_all_positions: true, ..ClientMargin::default() });
        let known = |newest: Option<Arc<Margins>>, day, minute| {
            MarginsInUse::new(newest, day, ist::at(day, 10, minute)).of_client("C1", true).map(|m| m.is_complete)
        };
        let of = |missing| margins(&[("C1", &whole)], missing);
        assert_eq!(known(of(vec![]), DAY, 0), Some(true));
        assert_eq!(known(of(vec![]), DAY, 1), Some(false));
        assert_eq!(known(of(vec!["One".into()]), DAY, 0), Some(false));
        assert_eq!(known(of(vec![]), DAY.tomorrow().unwrap(), 0), None);
        assert_eq!(known(margins(&[], vec![]), DAY, 0), None, "it has positions and is not in the margins yet");
        let now = MarginsInUse::new(of(vec![]), DAY, ist::at(DAY, 10, 0));
        assert_eq!(now.of_client("C2", false).map(|m| (m.total, m.is_complete)), Some((Decimal::ZERO, true)));
    }

    #[test]
    fn e3_a_client_who_never_needed_a_margin_has_a_peak_of_zero() {
        let nothing = Arc::new(ClientMargin { has_all_positions: true, ..ClientMargin::default() });
        let now = MarginsInUse::new(margins(&[("C1", &nothing)], vec![]), DAY, ist::at(DAY, 10, 0));
        let peak = |client| now.peak_of(client, true).map(|m| (m.total, m.is_complete));
        assert_eq!(peak("C1"), Some((Decimal::ZERO, true)));
        assert_eq!(peak("C2"), None, "it is not in the margins yet");
    }

    #[test]
    fn a_margin_that_was_calculated_again_differs() {
        let (one, two) = (Arc::new(ClientMargin::default()), Arc::new(ClientMargin::default()));
        let of = |clients: &[(&str, &Arc<ClientMargin>)]| {
            MarginsInUse::new(margins(clients, vec![]), DAY, ist::at(DAY, 10, 0))
        };
        let before = of(&[("C1", &one), ("C2", &one)]);
        let after = of(&[("C1", &one), ("C2", &two), ("C3", &one)]);
        let differs = |client| after.differ_for(client, &before);
        assert_eq!(["C1", "C2", "C3", "C4"].map(differs), [false, true, true, false]);
        assert!(!after.differ_for_everybody(&before));
        assert!(after.differ_for_everybody(&MarginsInUse::default()));
    }
}
