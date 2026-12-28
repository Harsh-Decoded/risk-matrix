//! Stands in for the prices of the market-data module until that module has them, under the names agreed with it.
//! Then this file goes.

use std::collections::HashMap;

use jiff::Timestamp;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Greeks {
    pub volatility: f64,
    pub delta: f64,
    pub gamma: f64,
    /// Per day.
    pub theta: f64,
    /// Per point of volatility.
    pub vega: f64,
    /// What the option should cost at this volatility.
    pub theoretical: Decimal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Quote {
    pub last: Option<Decimal>,
    pub traded_today: bool,
    /// Of today, once the exchange has sent it.
    pub official_close: Option<Decimal>,
    pub changed_at: Option<Timestamp>,
    pub greeks: Option<Greeks>,
}

/// Where a contract's prices are, as long as the market is that of the same day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot(usize);

#[derive(Debug, Default)]
pub struct Market {
    slots: HashMap<i64, usize>,
    quotes: Vec<(Quote, u64)>,
}

impl Market {
    pub fn made_up(quotes: impl IntoIterator<Item = (i64, Quote)>) -> Self {
        let mut out = Self::default();
        for (contract, quote) in quotes {
            out.set(contract, quote);
        }
        out
    }

    pub fn set(&mut self, contract: i64, quote: Quote) {
        match self.slots.get(&contract) {
            Some(at) => self.quotes[*at] = (quote, self.quotes[*at].1 + 1),
            None => {
                self.slots.insert(contract, self.quotes.len());
                self.quotes.push((quote, 1));
            }
        }
    }

    pub fn slot(&self, contract: i64) -> Option<Slot> {
        self.slots.get(&contract).copied().map(Slot)
    }

    pub fn quote(&self, slot: Slot) -> Quote {
        self.quotes[slot.0].0
    }

    /// Rises with every change of the quote.
    pub fn changes(&self, slot: Slot) -> u64 {
        self.quotes[slot.0].1
    }
}
