//! The newest price of every contract of the loaded day. One thread for each segment writes, everybody reads.

mod build;
mod greeks;
mod kept;
mod shocks;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Exchange, Segment};
use reference::{Contract, Identity, Side, Snapshot};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::domain::forward::Curve;
use crate::domain::news::{ContractName, Mark, News};
use crate::domain::quote::Quote;

pub use greeks::GreeksReport;
pub use kept::{Kept, KeptIndex, KeptPrice, KeptRatio, KeptTrade};

/// The place of a contract in one [`Market`]. A newer market has other places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Slot(u32);

/// What became of one piece of news.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Yes,
    /// The loaded day does not have the contract.
    UnknownContract,
    /// The loaded day is not today, and yesterday's number of one contract can belong to another today.
    OtherDay,
}

pub struct Market {
    day: Arc<Snapshot>,
    segments: HashMap<Segment, SegmentTable>,
    /// By the permanent number of the contract.
    slots: HashMap<i64, Slot>,
    places: Vec<Place>,
    curves: Vec<CurveCell>,
    chains: Vec<Chain>,
    /// By the symbol of the index's futures and options.
    indexes: HashMap<(Exchange, String), usize>,
    spots: HashMap<i64, SpotFrom>,
    wanted: Mutex<Vec<Slot>>,
}

struct SegmentTable {
    date: Date,
    /// The day from midnight to midnight in India.
    from: Timestamp,
    until: Timestamp,
    /// What is heard before this moment is about the day before.
    trades: Timestamp,
    /// No official closing price is fixed before this moment.
    closes: Timestamp,
    tokens: HashMap<i64, Slot>,
    /// Only for the segments whose messages say what a contract is.
    identities: HashMap<Identity, Slot>,
    slots: Range<u32>,
}

impl SegmentTable {
    fn has(&self, moment: Timestamp) -> bool {
        self.from <= moment && moment < self.until
    }
}

struct Place {
    contract_id: i64,
    role: Role,
    changes: AtomicU64,
    held: Mutex<Held>,
}

/// What a contract is to the other contracts of its underlying.
enum Role {
    /// The curve is there when this is the share that futures and options on the same exchange are about.
    Cash {
        curve: Option<usize>,
    },
    Future {
        curve: usize,
        expiry: Timestamp,
    },
    Option(OptionRole),
}

struct OptionRole {
    curve: usize,
    chain: usize,
    expiry: Timestamp,
    strike: f64,
    side: Side,
    /// Its price at yesterday's close.
    yesterday: Option<f64>,
    /// The smallest price it can trade at.
    price_step: f64,
}

#[derive(Default)]
struct Held {
    quote: Quote,
    mark: Option<Mark>,
    /// For an option: what it was measured against when it last traded.
    forward: Option<f64>,
    /// Of the last trade, once somebody asked. The inner `None` means that the price explains no volatility.
    volatility: Option<Option<f64>>,
    yesterdays_volatility: Option<Option<f64>>,
}

/// The prices of one underlying on one exchange.
struct CurveCell {
    exchange: Exchange,
    underlying_id: i64,
    today: Mutex<Curve>,
    yesterday: Curve,
    yesterday_at: Timestamp,
    index_value: Mutex<Option<(Decimal, Timestamp)>>,
}

/// The options of one underlying and expiry on one exchange.
struct Chain(Vec<(f64, Slot)>);

/// Where the current price of an underlying comes from.
enum SpotFrom {
    Index(usize),
    /// The first of these that traded today.
    Contracts(Vec<Slot>),
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    // A thread that crashed with the lock leaves a price that is at worst old. The other segments must go on.
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Market {
    pub fn new(day: Arc<Snapshot>) -> Self {
        build::market(day)
    }

    /// For tests of other modules: a market with these prices and nothing else.
    pub fn made_up(day: Arc<Snapshot>, quotes: impl IntoIterator<Item = (i64, Quote)>) -> Self {
        let out = Self::new(day);
        for (contract_id, quote) in quotes {
            if let Some(slot) = out.slot(contract_id) {
                out.change(slot, |held| held.quote = quote);
            }
        }
        out
    }

    pub fn day(&self) -> &Arc<Snapshot> {
        &self.day
    }

    pub fn slot(&self, contract_id: i64) -> Option<Slot> {
        self.slots.get(&contract_id).copied()
    }

    /// A contract of the day by its permanent number.
    pub fn contract(&self, contract_id: i64) -> Option<(Segment, &Contract)> {
        let slot = self.slot(contract_id)?.0;
        let (segment, table) = self.segments.iter().find(|(_, table)| table.slots.contains(&slot))?;
        // the places of a segment are in the order of its contracts
        let contract = self.day.days.get(segment)?.contracts().get((slot - table.slots.start) as usize)?;
        Some((*segment, contract))
    }

    pub fn quote(&self, slot: Slot) -> Quote {
        lock(&self.place(slot).held).quote
    }

    /// When the last trade took place, which can be days ago. BSE gives no time, so there it is when the trade was heard
    /// of, and nothing is known of an earlier day.
    pub fn traded_at(&self, contract_id: i64) -> Option<Timestamp> {
        let held = lock(&self.place(self.slot(contract_id)?).held);
        match held.mark? {
            Mark::Time(at) => Timestamp::from_nanosecond(at.into()).ok(),
            Mark::Quantity(_) => held.quote.changed_at.filter(|_| held.quote.traded_today),
        }
    }

    /// Rises with every change of the quote. Read it before the quote: then no change is missed.
    pub fn changes(&self, slot: Slot) -> u64 {
        self.place(slot).changes.load(Ordering::Acquire)
    }

    /// Today's price of the underlying itself.
    pub fn spot(&self, underlying_id: i64) -> Option<Decimal> {
        match self.spots.get(&underlying_id)? {
            SpotFrom::Index(curve) => lock(&self.curves[*curve].index_value).map(|(value, _)| value),
            SpotFrom::Contracts(slots) => {
                slots.iter().map(|s| self.quote(*s)).find(|q| q.traded_today).and_then(|q| q.last)
            }
        }
    }

    /// Takes in what an exchange said. `now` is when it was heard.
    pub fn take(&self, segment: Segment, news: &News, now: Timestamp) -> Taken {
        if let News::Index { symbol, value } = news {
            return self.take_index(segment.exchange(), symbol, *value, now);
        }
        let Some(table) = self.segments.get(&segment).filter(|t| t.has(now)) else {
            return Taken::OtherDay;
        };
        let slot = match news {
            News::Trade { token, .. } | News::Close { contract: ContractName::Token(token), .. } => {
                table.tokens.get(token)
            }
            News::Close { contract: ContractName::Identity(identity), .. } => table.identities.get(identity),
            News::Index { .. } => None,
        };
        let Some(slot) = slot.copied() else { return Taken::UnknownContract };
        match *news {
            News::Close { price, .. } if price > Decimal::ZERO && now >= table.closes => {
                self.change(slot, |held| held.quote.official_close = Some(price));
            }
            News::Trade { price, mark, .. } if is_price(segment, price) => {
                let mark = match mark {
                    Mark::Quantity(_) if now < table.trades => Mark::Quantity(0),
                    mark => mark,
                };
                let today = match mark {
                    Mark::Time(at) => {
                        Timestamp::from_nanosecond(at.into()).is_ok_and(|at| (table.from..table.until).contains(&at))
                    }
                    Mark::Quantity(quantity) => quantity > 0,
                };
                self.take_trade(slot, price, mark, today, now);
            }
            _ => {}
        }
        Taken::Yes
    }

    fn take_trade(&self, slot: Slot, price: Decimal, mark: Mark, today: bool, now: Timestamp) {
        let mut is_new = false;
        self.change(slot, |held| {
            let repeated = held.mark == Some(mark) && held.quote.last == Some(price);
            if repeated || held.mark.is_some_and(|m| m.number() > mark.number()) {
                return;
            }
            is_new = true;
            held.mark = Some(mark);
            held.quote.last = Some(price);
            held.quote.traded_today = today;
            held.quote.changed_at = Some(now);
            held.volatility = None;
            held.forward = match &self.place(slot).role {
                Role::Option(o) if today => lock(&self.curves[o.curve].today).forward(o.expiry, now),
                _ => None,
            };
        });
        if is_new && today {
            self.tell_options(slot, price, now);
        }
    }

    /// Options are measured against the shares and futures of their underlying.
    fn tell_options(&self, slot: Slot, price: Decimal, at: Timestamp) {
        let Some(price) = price.to_f64() else { return };
        match &self.place(slot).role {
            Role::Cash { curve: Some(curve) } => lock(&self.curves[*curve].today).spot_moved(price, at),
            Role::Future { curve, expiry } => lock(&self.curves[*curve].today).future_moved(*expiry, price, at),
            Role::Cash { curve: None } | Role::Option(_) => {}
        }
    }

    /// An index without futures and options is of no use here, and no sign of a wrong day either.
    fn take_index(&self, exchange: Exchange, symbol: &str, value: Decimal, now: Timestamp) -> Taken {
        let today = self.segments.iter().find(|(s, t)| s.exchange() == exchange && t.has(now));
        let Some((_, table)) = today else { return Taken::OtherDay };
        if value <= Decimal::ZERO || now < table.trades {
            return Taken::Yes;
        }
        let Some(at) = self.indexes.get(&(exchange, symbol.to_string())) else { return Taken::Yes };
        let curve = &self.curves[*at];
        *lock(&curve.index_value) = Some((value, now));
        if let Some(value) = value.to_f64() {
            lock(&curve.today).spot_moved(value, now);
        }
        Taken::Yes
    }

    fn place(&self, slot: Slot) -> &Place {
        &self.places[slot.0 as usize]
    }

    fn change(&self, slot: Slot, how: impl FnOnce(&mut Held)) {
        let place = self.place(slot);
        let mut held = lock(&place.held);
        let before = held.quote;
        how(&mut held);
        if held.quote != before {
            // inside the lock: whoever sees the new number also gets the new quote
            place.changes.fetch_add(1, Ordering::Release);
        }
    }
}

/// Only on MCX a price below zero is a price.
fn is_price(segment: Segment, price: Decimal) -> bool {
    price > Decimal::ZERO || (segment == Segment::Mcx && price < Decimal::ZERO)
}

#[cfg(test)]
pub mod tests;
