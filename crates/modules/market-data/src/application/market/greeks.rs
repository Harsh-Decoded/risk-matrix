//! Volatility and Greeks of the options that somebody asked for.

use std::collections::{BTreeMap, HashMap};

use jiff::Timestamp;
use kernel::{Check, State};
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};

use super::{Market, OptionRole, Role, Slot, lock};
use crate::domain::option_price::Moment;
use crate::domain::quote::{Greeks, NoGreeks, Quote, VolatilityFrom};

const SECONDS_A_YEAR: f64 = 365.0 * 86_400.0;
/// A trade this old is no longer measured against a price of the underlying that came later.
const SAME_MOMENT_SECONDS: i64 = 60;
/// So many options around the price of the underlying are searched for a volatility.
const NEAR_THE_MONEY: usize = 20;

/// How the last renewal went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GreeksReport {
    pub wanted: usize,
    pub missing: BTreeMap<NoGreeks, usize>,
}

impl GreeksReport {
    /// `None` when nobody asked for any.
    pub fn check(&self) -> Option<Check> {
        if self.wanted == 0 {
            return None;
        }
        let reasons: Vec<String> = self.missing.iter().map(|(why, n)| format!("{n}: {}", why.words())).collect();
        let missing: usize = self.missing.values().sum();
        Some(if missing == 0 {
            Check::new("Greeks", State::Ok, format!("of {} options", self.wanted))
        } else {
            let text = format!("{missing} of {} options have none ({})", self.wanted, reasons.join(", "));
            Check::new("Greeks", State::Warning, text)
        })
    }
}

/// Volatilities at the money by chain. They are looked for only once in a renewal.
type AtTheMoney = HashMap<usize, Option<f64>>;

impl OptionRole {
    pub(super) fn moment(&self, forward: f64, at: Timestamp) -> Moment {
        let years = (self.expiry.as_second() - at.as_second()) as f64 / SECONDS_A_YEAR;
        Moment { side: self.side, strike: self.strike, forward, years }
    }
}

impl Market {
    /// Greeks are calculated for these options from now on, and for no others.
    pub fn want_greeks(&self, contract_ids: impl IntoIterator<Item = i64>) {
        let mut slots: Vec<Slot> = contract_ids
            .into_iter()
            .filter_map(|id| self.slot(id))
            .filter(|s| matches!(self.place(*s).role, Role::Option(_)))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        let before = std::mem::replace(&mut *lock(&self.wanted), slots.clone());
        for slot in before.into_iter().filter(|s| slots.binary_search(s).is_err()) {
            self.change(slot, |held| (held.quote.greeks, held.quote.no_greeks) = (None, None));
        }
    }

    /// Quotes with Greeks for the moment `now`, without asking for them from now on.
    pub fn look(&self, contract_ids: impl IntoIterator<Item = i64>, now: Timestamp) -> Vec<Quote> {
        let mut at_the_money = AtTheMoney::new();
        let slots = contract_ids.into_iter().map(|id| self.slot(id));
        slots
            .map(|slot| {
                let Some(slot) = slot else { return Quote::default() };
                let mut quote = self.quote(slot);
                if let Role::Option(option) = &self.place(slot).role {
                    let greeks = self.greeks(slot, option, now, &mut at_the_money);
                    (quote.greeks, quote.no_greeks) = (greeks.ok(), greeks.err());
                }
                quote
            })
            .collect()
    }

    /// The contracts of the last [`Market::want_greeks`].
    pub fn wanted(&self) -> Vec<i64> {
        lock(&self.wanted).iter().map(|s| self.place(*s).contract_id).collect()
    }

    /// What an option is measured against now, and whether today's prices tell it. Before the first of them it is
    /// the one of yesterday's close.
    pub(super) fn forward(&self, option: &OptionRole, now: Timestamp) -> Option<(f64, bool)> {
        let curve = &self.curves[option.curve];
        let today = lock(&curve.today).forward(option.expiry, now);
        today.map(|price| (price, true)).or_else(|| self.yesterdays_forward(option).map(|price| (price, false)))
    }

    fn yesterdays_forward(&self, option: &OptionRole) -> Option<f64> {
        let curve = &self.curves[option.curve];
        curve.yesterday.forward(option.expiry, curve.yesterday_at)
    }

    /// Calculates the Greeks of the wanted options for the moment `now`.
    pub fn renew_greeks(&self, now: Timestamp) -> GreeksReport {
        // whole minutes: otherwise every option changes every second even when nothing trades
        let now = Timestamp::from_second(now.as_second().div_euclid(60) * 60).unwrap_or(now);
        let wanted = lock(&self.wanted).clone();
        let mut at_the_money = AtTheMoney::new();
        let mut report = GreeksReport { wanted: wanted.len(), missing: BTreeMap::new() };
        for slot in wanted {
            let Role::Option(option) = &self.place(slot).role else { continue };
            let greeks = self.greeks(slot, option, now, &mut at_the_money);
            if let Err(why) = greeks {
                *report.missing.entry(why).or_default() += 1;
            }
            self.change(slot, |held| (held.quote.greeks, held.quote.no_greeks) = (greeks.ok(), greeks.err()));
        }
        report
    }

    fn greeks(
        &self,
        slot: Slot,
        option: &OptionRole,
        now: Timestamp,
        at_the_money: &mut AtTheMoney,
    ) -> Result<Greeks, NoGreeks> {
        let (forward, underlying_traded_today) = self.forward(option, now).ok_or(NoGreeks::NoUnderlyingPrice)?;
        let (volatility, volatility_from) = if now >= option.expiry {
            (0.0, VolatilityFrom::Expired)
        } else if let Some(own) = self.volatility_of_last_trade(slot, option, now) {
            (own, VolatilityFrom::LastTrade)
        } else if let Some(yesterdays) = self.volatility_of_yesterday(slot, option) {
            (yesterdays, VolatilityFrom::YesterdaysClose)
        } else {
            let found = *at_the_money
                .entry(option.chain)
                .or_insert_with(|| self.volatility_at_the_money(option.chain, forward, now));
            (found.ok_or(NoGreeks::NoVolatility)?, VolatilityFrom::AtTheMoney)
        };
        let moment = option.moment(forward, now);
        let moves = moment.moves(volatility);
        let least = if now >= option.expiry { 0.0 } else { option.price_step };
        Ok(Greeks {
            volatility,
            volatility_from,
            underlying_traded_today,
            delta: moves.delta,
            gamma: moves.gamma,
            theta: moves.theta,
            vega: moves.vega,
            theoretical: Decimal::from_f64(moment.price(volatility).max(least)).unwrap_or_default().round_dp(4),
        })
    }

    fn volatility_of_last_trade(&self, slot: Slot, option: &OptionRole, now: Timestamp) -> Option<f64> {
        let mut held = lock(&self.place(slot).held);
        if let Some(known) = held.volatility {
            return known;
        }
        let price = held.quote.last.filter(|_| held.quote.traded_today)?.to_f64()?;
        let at = held.quote.changed_at?;
        if held.forward.is_none() && now.as_second() - at.as_second() <= SAME_MOMENT_SECONDS {
            // in the first seconds of the day an option can trade before its underlying
            held.forward = lock(&self.curves[option.curve].today).forward(option.expiry, now);
        }
        let found = option.moment(held.forward?, at).implied_volatility(price);
        held.volatility = Some(found);
        found
    }

    fn volatility_of_yesterday(&self, slot: Slot, option: &OptionRole) -> Option<f64> {
        let mut held = lock(&self.place(slot).held);
        *held.yesterdays_volatility.get_or_insert_with(|| {
            let at = self.curves[option.curve].yesterday_at;
            option.moment(self.yesterdays_forward(option)?, at).implied_volatility(option.yesterday?)
        })
    }

    /// The mean of call and put at the nearest strike that has a volatility. One of today further away is better than
    /// one of yesterday.
    fn volatility_at_the_money(&self, chain: usize, forward: f64, now: Timestamp) -> Option<f64> {
        let mut options = self.chains[chain].0.clone();
        options.sort_by(|a, b| (a.0 - forward).abs().total_cmp(&(b.0 - forward).abs()).then(a.0.total_cmp(&b.0)));
        options.truncate(NEAR_THE_MONEY);
        let search = |volatility: &dyn Fn(Slot, &OptionRole) -> Option<f64>| {
            options.chunk_by(|a, b| a.0 == b.0).find_map(|of_strike| {
                let found: Vec<f64> = of_strike
                    .iter()
                    .filter_map(|(_, slot)| match &self.place(*slot).role {
                        Role::Option(option) => volatility(*slot, option),
                        Role::Cash { .. } | Role::Future { .. } => None,
                    })
                    .collect();
                (!found.is_empty()).then(|| found.iter().sum::<f64>() / found.len() as f64)
            })
        };
        search(&|slot, option| self.volatility_of_last_trade(slot, option, now))
            .or_else(|| search(&|slot, option| self.volatility_of_yesterday(slot, option)))
    }
}
