//! The figures of one client that the rules of the desk look at.

use std::collections::BTreeSet;
use std::sync::Arc;

use positions::{Kind, Live, PositionView, TotalOf, Totals};
use rust_decimal::Decimal;

use crate::application::margins::MarginsInUse;
use crate::domain::alert::About;
use crate::domain::client::{Checked, ClientFigures, MarginInUse, OfUnderlying};
use crate::domain::open_interest::MarketWide;
use crate::domain::rule::InUse;
use crate::domain::rule::check::{Value, check};
use crate::domain::rule::figure::{Measure, Part};

/// What is known of a client who holds something or traded today.
pub struct Known<'a> {
    pub live: &'a Live,
    pub figures: &'a ClientFigures<'a>,
    /// Sorted by contract.
    pub positions: &'a [PositionView<'a>],
    pub margins: &'a MarginsInUse,
    pub market_wide: &'a MarketWide,
}

impl Known<'_> {
    pub fn check(&self, rules: &[&InUse], out: &mut Checked) {
        if self.positions.is_empty() {
            return;
        }
        for in_use in rules {
            check(&self.figures.client, &in_use.rule, self.values(in_use), |about| self.place(about), out);
        }
    }

    fn values(&self, in_use: &InUse) -> Vec<Value> {
        let figure = in_use.rule.line.figure;
        let mut values = match figure.measure {
            Measure::Margin | Measure::MarginPercent if figure.part == Part::Underlying => {
                self.of_margins(figure.measure == Measure::MarginPercent)
            }
            Measure::Margin
            | Measure::MarginPercent
            | Measure::MarginAvailable
            | Measure::PeakMargin
            | Measure::PeakShortfall => vec![self.of_margin(figure.measure)],
            Measure::Quantity => {
                let quantity = |p: &PositionView<'_>| certain(About::Contract(p.contract.id), p.holding.net().into());
                self.positions_for(in_use).map(quantity).collect()
            }
            Measure::OpenInterest => of_underlyings(&self.figures.open_interest),
            Measure::OpenInterestPercent => self.of_the_market(&self.figures.open_interest),
            Measure::DeltaOpenInterest => of_underlyings(&self.figures.delta_open_interest),
            Measure::DeltaOpenInterestPercent => self.of_the_market(&self.figures.delta_open_interest),
            _ => self.of_positions(in_use),
        };
        values.retain(|value| match value.about {
            About::Underlying(id) => in_use.looks_at(id),
            _ => true,
        });
        // the exchange's own count does not go by our positions
        let is_theirs = matches!(figure.measure, Measure::DeltaOpenInterest | Measure::DeltaOpenInterestPercent);
        if self.figures.misses_positions && !is_theirs {
            values.iter_mut().for_each(|value| value.is_certain = false);
        }
        values
    }

    /// What follows from the positions and their prices.
    fn of_positions(&self, in_use: &InUse) -> Vec<Value> {
        let figure = in_use.rule.line.figure;
        let client = || Arc::clone(&self.figures.client);
        let sum =
            |about, of: TotalOf| self.value(figure.measure, about, &self.live.total(&of).cloned().unwrap_or_default());
        match figure.part {
            Part::Client => vec![sum(About::Everything, TotalOf::Client(client()))],
            Part::Options => vec![sum(About::Everything, TotalOf::Kind(client(), Kind::Option))],
            Part::Futures => vec![sum(About::Everything, TotalOf::Kind(client(), Kind::Future))],
            Part::Shares => vec![sum(About::Everything, TotalOf::Kind(client(), Kind::Share))],
            Part::Segment => {
                let segments = self.figures.segments.iter().map(|(segment, _)| *segment);
                segments.map(|s| sum(About::Segment(s), TotalOf::Segment(client(), s))).collect()
            }
            Part::Underlying => {
                let underlyings: BTreeSet<i64> = self.positions.iter().map(|p| p.contract.underlying_id).collect();
                underlyings.into_iter().map(|u| sum(About::Underlying(u), TotalOf::Underlying(client(), u))).collect()
            }
            Part::Position => {
                let of = |p: &PositionView<'_>| {
                    self.value(figure.measure, About::Contract(p.contract.id), &Totals::from(p.figures))
                };
                self.positions_for(in_use).map(of).collect()
            }
        }
    }

    fn positions_for(&self, in_use: &InUse) -> impl Iterator<Item = &PositionView<'_>> {
        self.positions.iter().filter(|p| in_use.looks_at(p.contract.underlying_id))
    }

    fn value(&self, measure: Measure, about: About, totals: &Totals) -> Value {
        let money = &totals.money;
        let amount = match measure {
            Measure::Mtm => money.day_mtm,
            Measure::TradesMtm => money.trades_mtm,
            Measure::GrossExposure => money.exposure,
            Measure::NetExposure => money.value,
            Measure::Cost => money.cost,
            Measure::Bought => money.bought,
            Measure::Sold => money.sold,
            Measure::Turnover => money.bought + money.sold,
            Measure::MtmPercent => return self.share_of_funds(about, money.day_mtm, totals.in_doubt == 0),
            Measure::LossPercent => {
                let loss = (-money.day_mtm).max(Decimal::ZERO);
                return self.share_of_funds(about, loss, totals.in_doubt == 0);
            }
            Measure::Delta => {
                return Value { about, amount: Some(totals.sensitivity.delta), is_certain: totals.without_greeks == 0 };
            }
            // no sum over positions has them
            _ => return unknown(about),
        };
        Value { about, amount: Some(amount), is_certain: totals.in_doubt == 0 }
    }

    fn share_of_funds(&self, about: About, amount: Decimal, is_certain: bool) -> Value {
        let share = match self.figures.funds {
            Some(funds) => Some(Value::share(amount, funds)),
            None => amount.is_zero().then_some(Decimal::ZERO),
        };
        Value { about, amount: share, is_certain }
    }

    fn of_margin(&self, measure: Measure) -> Value {
        let about = About::Everything;
        let margin = match measure {
            Measure::PeakMargin | Measure::PeakShortfall => self.margins.peak_of(&self.figures.client, true),
            _ => self.figures.margin,
        };
        let Some(MarginInUse { total, is_complete: is_certain }) = margin else { return unknown(about) };
        let funds = self.figures.funds;
        let amount = match measure {
            Measure::MarginPercent => return self.share_of_funds(about, total, is_certain),
            Measure::MarginAvailable => funds.map(|funds| funds - total),
            Measure::PeakShortfall => funds.map(|funds| (total - funds).max(Decimal::ZERO)),
            _ => Some(total),
        };
        Value { about, amount, is_certain }
    }

    /// The margin of each underlying, or its share of the sum of them.
    fn of_margins(&self, are_shares: bool) -> Vec<Value> {
        let (Some(margins), Some(all)) = (self.margins.by_underlying(&self.figures.client), self.figures.margin) else {
            return vec![unknown(About::Everything)];
        };
        let sum: Decimal = margins.values().sum();
        let value = |(id, margin)| Value {
            about: About::Underlying(id),
            amount: Some(if are_shares { Value::share(margin, sum) } else { margin }),
            is_certain: all.is_complete,
        };
        margins.into_iter().map(value).collect()
    }

    /// In % of what the whole market may hold. An underlying that has no such limit is left out.
    fn of_the_market(&self, quantities: &[OfUnderlying<'_>]) -> Vec<Value> {
        if self.market_wide.of.is_none() {
            return quantities.first().map(|_| unknown(About::Everything)).into_iter().collect();
        }
        let share = |of: &OfUnderlying<'_>| {
            let limit = *self.market_wide.limits.get(&of.id)?;
            Some(certain(About::Underlying(of.id), Value::share(of.quantity.abs(), limit)))
        };
        quantities.iter().filter_map(share).collect()
    }

    fn place(&self, about: About) -> String {
        match about {
            About::Everything => String::new(),
            About::Segment(segment) => format!("in {segment}"),
            About::Underlying(id) => {
                let symbol = self.live.snapshot().underlyings.get(&id).map_or("?", |u| u.symbol.as_str());
                format!("in {symbol}")
            }
            About::Contract(id) => match self.positions.binary_search_by_key(&id, |p| p.contract.id) {
                Ok(at) => format!("in {} {}", self.positions[at].segment, self.positions[at].contract.identity),
                Err(_) => String::new(),
            },
        }
    }
}

const fn unknown(about: About) -> Value {
    Value { about, amount: None, is_certain: false }
}

const fn certain(about: About, amount: Decimal) -> Value {
    Value { about, amount: Some(amount), is_certain: true }
}

fn of_underlyings(quantities: &[OfUnderlying<'_>]) -> Vec<Value> {
    quantities.iter().map(|of| certain(About::Underlying(of.id), of.quantity)).collect()
}
