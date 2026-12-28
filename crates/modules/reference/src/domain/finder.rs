//! Finds a contract of the day by what another program calls it.

use std::collections::HashMap;
use std::sync::Arc;

use kernel::Segment;

use crate::domain::contract::Identity;
use crate::domain::snapshot::{Contract, Snapshot};

/// NSE's ordinary series, which others leave out when they name a share.
const USUAL_SERIES: &str = "EQ";

/// Positions in the segment's list of contracts.
#[derive(Default)]
struct Names {
    by_name: HashMap<String, usize>,
    by_identity: HashMap<Identity, usize>,
    /// Every series of a share.
    by_symbol: HashMap<String, Vec<usize>>,
    /// The symbol that an asset code stands for.
    asset_codes: HashMap<String, String>,
}

pub struct Finder {
    day: Arc<Snapshot>,
    names: HashMap<Segment, Names>,
}

impl Finder {
    pub fn new(day: Arc<Snapshot>) -> Self {
        let names = day.days.iter().map(|(segment, d)| {
            let mut names = Names::default();
            for (at, contract) in d.contracts().iter().enumerate() {
                if let Identity::Cash { symbol, .. } = &contract.identity {
                    names.by_symbol.entry(symbol.clone()).or_default().push(at);
                } else if let Some(name) = &contract.terms.name {
                    names.by_name.insert(name.to_uppercase(), at);
                }
                if let Some(code) = &contract.terms.asset_code {
                    let symbol = || contract.identity.symbol().to_string();
                    names.asset_codes.entry(code.to_uppercase()).or_insert_with(symbol);
                }
                names.by_identity.insert(contract.identity.clone(), at);
            }
            (*segment, names)
        });
        Self { names: names.collect(), day }
    }

    pub fn day(&self) -> &Arc<Snapshot> {
        &self.day
    }

    pub fn by_token(&self, segment: Segment, token: i64) -> Option<&Contract> {
        self.day.days.get(&segment)?.by_token(token)
    }

    /// The exchange's own name for a future or an option.
    pub fn by_name(&self, segment: Segment, name: &str) -> Option<&Contract> {
        let at = self.names.get(&segment)?.by_name.get(&name.trim().to_uppercase())?;
        self.contract(segment, *at)
    }

    /// Exactly this contract, or else the one that the list of other names or the exchange's asset codes lead to. A
    /// share without a series is the one in the usual series, or the only one there is.
    pub fn by_identity(&self, segment: Segment, identity: &Identity) -> Option<&Contract> {
        self.exactly(segment, identity)
            .or_else(|| self.exactly(segment, &identity.with_symbol(self.other_symbol(segment, identity.symbol())?)))
    }

    /// The exchange's symbol for a name that others use.
    pub fn other_symbol(&self, segment: Segment, name: &str) -> Option<&str> {
        let other = self.day.other_names.get(&(segment, name.to_string()));
        other.or_else(|| self.names.get(&segment)?.asset_codes.get(name)).map(String::as_str)
    }

    /// A share in every series that the segment lists.
    pub fn series_of(&self, segment: Segment, symbol: &str) -> impl Iterator<Item = &Contract> {
        let all = self.names.get(&segment).and_then(|n| n.by_symbol.get(symbol));
        all.into_iter().flatten().filter_map(move |at| self.contract(segment, *at))
    }

    fn exactly(&self, segment: Segment, identity: &Identity) -> Option<&Contract> {
        let names = self.names.get(&segment)?;
        let found = names.by_identity.get(identity).copied();
        let at = found.or_else(|| match identity {
            Identity::Cash { symbol, series: None } => self.usual_series(segment, names.by_symbol.get(symbol)?),
            _ => None,
        })?;
        self.contract(segment, at)
    }

    fn usual_series(&self, segment: Segment, all: &[usize]) -> Option<usize> {
        let is_usual =
            |at: &usize| self.contract(segment, *at).is_some_and(|c| c.identity.series() == Some(USUAL_SERIES));
        all.iter().copied().find(is_usual).or(if let [only] = all { Some(*only) } else { None })
    }

    fn contract(&self, segment: Segment, at: usize) -> Option<&Contract> {
        self.day.days.get(&segment)?.contracts().get(at)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::{Decimal, dec};

    use super::*;
    use crate::domain::contract::{Side, Terms};
    use crate::domain::snapshot::{DayState, SegmentDay};

    fn contract(id: i64, name: Option<&str>, identity: Identity) -> Contract {
        let name = name.map(String::from);
        let terms = Terms {
            token: id * 10,
            name,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id: 1, closing: None }
    }

    fn share(symbol: &str, series: Option<&str>) -> Identity {
        Identity::Cash { symbol: symbol.into(), series: series.map(String::from) }
    }

    fn call(symbol: &str, strike: Decimal) -> Identity {
        Identity::Option { symbol: symbol.into(), expiry: date(2026, 12, 31), strike, side: Side::Call }
    }

    fn finder() -> Finder {
        let day = |contracts| SegmentDay::new(date(2026, 12, 29), DayState::Ready, contracts);
        let shares = vec![
            contract(1, Some("A Company"), share("ONE", Some("BE"))),
            contract(2, Some("A Company"), share("ONE", Some("EQ"))),
            contract(3, None, share("TWO", Some("BE"))),
            contract(4, None, share("THREE", Some("N1"))),
            contract(5, None, share("THREE", Some("N2"))),
        ];
        let options = vec![contract(6, Some("BANKEX26DEC60000CE"), call("BANKEX", dec!(60000.00)))];
        Finder::new(Arc::new(Snapshot {
            days: [(Segment::NseCash, day(shares)), (Segment::BseFo, day(options))].into(),
            other_names: [((Segment::BseFo, "BKX".into()), "BANKEX".into())].into(),
            ..Snapshot::default()
        }))
    }

    #[test]
    fn o2_a_contract_is_found_exactly_first_and_then_through_other_names() {
        let finder = finder();
        let id = |c: Option<&Contract>| c.map(|c| c.id);
        assert_eq!(id(finder.by_identity(Segment::BseFo, &call("BANKEX", dec!(60000)))), Some(6));
        assert_eq!(id(finder.by_identity(Segment::BseFo, &call("BKX", dec!(60000)))), Some(6));
        assert_eq!(id(finder.by_identity(Segment::BseFo, &call("BKX", dec!(60100)))), None);
        assert_eq!(id(finder.by_identity(Segment::NseFo, &call("BANKEX", dec!(60000)))), None);
        assert_eq!(id(finder.by_name(Segment::BseFo, " bankex26dec60000ce")), Some(6));
        assert_eq!(id(finder.by_token(Segment::BseFo, 60)), Some(6));
    }

    #[test]
    fn o2_an_asset_code_stands_for_its_symbol() {
        let mut sensex = contract(1, None, call("SENSEX", dec!(85000)));
        sensex.terms.asset_code = Some("BSX".into());
        let day = SegmentDay::new(date(2026, 12, 29), DayState::Ready, vec![sensex]);
        let finder = Finder::new(Arc::new(Snapshot { days: [(Segment::BseFo, day)].into(), ..Snapshot::default() }));
        assert!(finder.by_identity(Segment::BseFo, &call("BSX", dec!(85000))).is_some());
        assert!(finder.by_identity(Segment::BseFo, &call("BSX", dec!(85100))).is_none());
    }

    #[test]
    fn a_share_without_a_series_is_the_usual_one_or_the_only_one() {
        let finder = finder();
        let id = |symbol, series| finder.by_identity(Segment::NseCash, &share(symbol, series)).map(|c| c.id);
        assert_eq!((id("ONE", None), id("ONE", Some("BE")), id("ONE", Some("SM"))), (Some(2), Some(1), None));
        assert_eq!((id("TWO", None), id("THREE", None)), (Some(3), None));
    }
}
