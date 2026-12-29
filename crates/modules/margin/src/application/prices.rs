//! Prices of the market for the margins of shares. A share that nobody traded today stands at its last close.

use std::collections::HashMap;

use kernel::Segment;
use market_data::Market;
use positions::valuation_price;
use reference::Snapshot;
use rust_decimal::Decimal;

use crate::domain::closing::ClosingPrices;
use crate::domain::margin::Prices;

/// What stays the same for a whole snapshot.
pub struct Shares {
    pub closing: ClosingPrices,
    /// Where each share stands in the snapshot.
    places: HashMap<i64, (Segment, usize)>,
}

impl Shares {
    pub fn new(snapshot: &Snapshot) -> Self {
        let mut places = HashMap::new();
        for segment in [Segment::NseCash, Segment::BseCash] {
            let contracts = snapshot.days.get(&segment).into_iter().flat_map(|d| d.contracts().iter().enumerate());
            places.extend(contracts.map(|(place, c)| (c.id, (segment, place))));
        }
        Self { closing: ClosingPrices::new(snapshot), places }
    }

    /// `market` is of the same snapshot.
    pub fn at<'a>(&'a self, market: &'a Market) -> MarketPrices<'a> {
        MarketPrices { market, shares: self }
    }
}

pub struct MarketPrices<'a> {
    market: &'a Market,
    shares: &'a Shares,
}

impl Prices for MarketPrices<'_> {
    fn of_contract(&self, contract: i64) -> Option<Decimal> {
        let (segment, place) = self.shares.places.get(&contract)?;
        let contract = self.market.day().days.get(segment)?.contracts().get(*place)?;
        let quote = self.market.slot(contract.id).map(|slot| self.market.quote(slot)).unwrap_or_default();
        valuation_price(contract, &quote).map(|p| p.price)
    }

    fn of_underlying(&self, underlying: i64) -> Option<Decimal> {
        self.market.spot(underlying).or_else(|| self.shares.closing.of_underlying(underlying))
    }
}
