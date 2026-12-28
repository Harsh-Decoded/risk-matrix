//! The closing prices of the day before, for when there are no live ones.

use std::collections::HashMap;

use kernel::Segment;
use reference::{Identity, Snapshot};
use rust_decimal::Decimal;

use crate::domain::margin::Prices;

#[derive(Debug, Default)]
pub struct ClosingPrices {
    contracts: HashMap<i64, Decimal>,
    underlyings: HashMap<i64, Decimal>,
}

impl ClosingPrices {
    pub fn new(day: &Snapshot) -> Self {
        let mut out = Self::default();
        // NSE's price speaks for a share that both exchanges list, and there the one of its ordinary series
        for segment in [Segment::BseCash, Segment::NseCash] {
            for contract in day.days.get(&segment).into_iter().flat_map(|d| d.contracts()) {
                let Some(price) = contract.closing.as_ref().and_then(|c| c.close) else { continue };
                out.contracts.insert(contract.id, price);
                let is_ordinary = matches!(&contract.identity, Identity::Cash { series: None, .. })
                    || contract.identity.series() == Some("EQ");
                if is_ordinary || !out.underlyings.contains_key(&contract.underlying_id) {
                    out.underlyings.insert(contract.underlying_id, price);
                }
            }
        }
        out
    }
}

impl Prices for ClosingPrices {
    fn of_contract(&self, contract: i64) -> Option<Decimal> {
        self.contracts.get(&contract).copied()
    }

    fn of_underlying(&self, underlying: i64) -> Option<Decimal> {
        self.underlyings.get(&underlying).copied()
    }
}
