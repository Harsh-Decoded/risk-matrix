//! What is carried over to a newer market of the same day, and over a restart.

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Exchange, Segment};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use super::{CurveCell, Market, Slot, lock};
use crate::domain::news::Mark;

/// One contract's prices of today.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptPrice {
    pub contract_id: i64,
    pub last: Option<KeptTrade>,
    pub official_close: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeptTrade {
    pub price: Decimal,
    pub mark: Mark,
    pub heard_at: Timestamp,
    /// For an option: what it was measured against.
    pub forward: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeptIndex {
    pub exchange: Exchange,
    pub underlying_id: i64,
    pub value: Decimal,
    pub heard_at: Timestamp,
}

/// The distance between a future and its underlying.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptRatio {
    pub exchange: Exchange,
    pub underlying_id: i64,
    pub expiry: Timestamp,
    pub ratio: f64,
}

/// Everything of a market that cannot be calculated again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kept {
    pub days: Vec<(Segment, Date)>,
    pub prices: Vec<KeptPrice>,
    pub indexes: Vec<KeptIndex>,
    pub ratios: Vec<KeptRatio>,
}

impl Market {
    pub fn keep(&self) -> Kept {
        let mut out = Kept { days: self.segments.iter().map(|(s, t)| (*s, t.date)).collect(), ..Kept::default() };
        out.days.sort_unstable();
        for place in &self.places {
            let held = lock(&place.held);
            let (quote, forward) = (held.quote, held.forward);
            let last = match (quote.last, held.mark, quote.changed_at) {
                (Some(price), Some(mark), Some(heard_at)) if quote.traded_today => {
                    Some(KeptTrade { price, mark, heard_at, forward })
                }
                _ => None,
            };
            if last.is_some() || quote.official_close.is_some() {
                let (contract_id, official_close) = (place.contract_id, quote.official_close);
                out.prices.push(KeptPrice { contract_id, last, official_close });
            }
        }
        for curve in &self.curves {
            let (exchange, underlying_id) = (curve.exchange, curve.underlying_id);
            if let Some((value, heard_at)) = *lock(&curve.index_value) {
                out.indexes.push(KeptIndex { exchange, underlying_id, value, heard_at });
            }
            let ratios = lock(&curve.today).ratios();
            out.ratios.extend(ratios.into_iter().map(|(expiry, ratio)| KeptRatio {
                exchange,
                underlying_id,
                expiry,
                ratio,
            }));
        }
        out
    }

    /// Brings back what an earlier market of the same day knew, wherever this one knows nothing newer. A segment whose
    /// day is another one starts empty.
    pub fn take_back(&self, kept: &Kept) {
        let same_day = |segment: &Segment| {
            self.segments.get(segment).is_some_and(|table| kept.days.contains(&(*segment, table.date)))
        };
        let tables: Vec<_> = self.segments.iter().filter(|(s, _)| same_day(s)).map(|(_, table)| table).collect();
        let belongs = |slot: &Slot| tables.iter().any(|t| t.slots.contains(&slot.0));

        for known in &kept.ratios {
            if let Some(curve) = self.curve(known.exchange, known.underlying_id) {
                lock(&curve.today).remember_ratio(known.expiry, known.ratio);
            }
        }
        for index in &kept.indexes {
            if !Segment::ALL.iter().any(|s| s.exchange() == index.exchange && same_day(s)) {
                continue;
            }
            let Some(curve) = self.curve(index.exchange, index.underlying_id) else { continue };
            let mut held = lock(&curve.index_value);
            if held.is_none_or(|(_, at)| at < index.heard_at) {
                *held = Some((index.value, index.heard_at));
                if let Some(value) = index.value.to_f64() {
                    lock(&curve.today).spot_moved(value, index.heard_at);
                }
            }
        }
        for price in &kept.prices {
            let Some(slot) = self.slot(price.contract_id).filter(belongs) else { continue };
            self.change(slot, |held| {
                held.quote.official_close = held.quote.official_close.or(price.official_close);
            });
            if let Some(last) = &price.last {
                self.take_trade(slot, last.price, last.mark, true, last.heard_at);
                self.change(slot, |held| {
                    if held.mark == Some(last.mark) && held.quote.last == Some(last.price) {
                        held.forward = last.forward;
                        held.volatility = None;
                    }
                });
            }
        }
    }

    fn curve(&self, exchange: Exchange, underlying_id: i64) -> Option<&CurveCell> {
        self.curves.iter().find(|c| c.exchange == exchange && c.underlying_id == underlying_id)
    }
}
