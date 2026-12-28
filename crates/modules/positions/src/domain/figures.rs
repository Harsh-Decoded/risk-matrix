//! What a position is worth and what it gained, and sums of that. Money is in rupees.

use std::ops::{AddAssign, SubAssign};

use market_data::Greeks;
use reference::Identity;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;

use crate::domain::book::Holding;
use crate::domain::price::{PriceSource, ValuationPrice};

/// What kind of contract a position is in. Money paid and gained is shown apart for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Option,
    Future,
    Share,
}

impl Kind {
    pub fn of(identity: &Identity) -> Self {
        match identity {
            Identity::Cash { .. } => Self::Share,
            Identity::Future { .. } => Self::Future,
            Identity::Option { .. } => Self::Option,
        }
    }
}

/// What all positions in one contract share for the whole day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Basis {
    /// What quantity 1 gains when the price rises by 1, in the currency of the contract.
    pub multiplier: Decimal,
    /// `None` when the contract is quoted in another currency and its rate is not known.
    pub rupees_per_unit: Option<Decimal>,
    /// The price that the MTM of the day starts from.
    pub previous: Option<Decimal>,
    /// Whether the contract's segment trades on this day.
    pub open: bool,
    pub kind: Kind,
}

/// What all positions in one contract share until the next price.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mark {
    pub price: Option<ValuationPrice>,
    pub greeks: Option<Greeks>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sensitivity {
    /// In units of the underlying.
    pub delta: Decimal,
    pub gamma: Decimal,
    /// In rupees per day.
    pub theta: Decimal,
    /// In rupees per point of volatility.
    pub vega: Decimal,
}

/// In rupees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Money {
    pub day_mtm: Decimal,
    /// Of today's trades alone.
    pub trades_mtm: Decimal,
    /// Since the start of the month.
    pub month_mtm: Decimal,
    /// What the position is worth now, whether it is bought or sold.
    pub exposure: Decimal,
    /// The same, but below zero when sold.
    pub value: Decimal,
    /// What the open quantity cost: above zero when it was paid for, below when money came in, nothing when flat.
    pub cost: Decimal,
    /// Of today's trades.
    pub bought: Decimal,
    pub sold: Decimal,
}

/// Of one position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Figures {
    /// The price in use.
    pub price: Option<ValuationPrice>,
    /// Whether a price or a rate was missing, so that somebody has to look.
    pub in_doubt: bool,
    /// `None` when the rate of the contract's currency is not known: money in another currency is never added to rupees.
    pub money: Option<Money>,
    /// `None` when the Greeks are not known.
    pub sensitivity: Option<Sensitivity>,
}

impl Figures {
    /// `cost` is that of the opening position, in the currency of the contract.
    pub fn new(holding: &Holding, cost: Decimal, basis: &Basis, mark: &Mark) -> Self {
        let net = holding.net();
        let amount = |quantity: i64, price: Decimal| Decimal::from(quantity) * price * basis.multiplier;
        let (bought, sold) = (holding.bought_value * basis.multiplier, holding.sold_value * basis.multiplier);
        let paid = cost + bought - sold;
        let price = mark.price.or_else(|| {
            let (paid, quantity) = if net == 0 { (cost, holding.carried) } else { (paid, net) };
            let price = || (paid / amount(quantity, Decimal::ONE)).round_dp(6);
            (quantity != 0).then(|| ValuationPrice { price: price(), from: PriceSource::OwnAverage })
        });
        let value = match mark.price {
            _ if net == 0 => Decimal::ZERO,
            Some(p) => amount(net, p.price),
            // the average is rounded, and what was paid is not
            None => paid,
        };
        let start = basis.previous.map_or(cost, |p| amount(holding.carried, p));
        let of_trades = price.map_or(Decimal::ZERO, |p| amount(holding.bought - holding.sold, p.price));
        let money = basis.rupees_per_unit.map(|rate| Money {
            day_mtm: if basis.open { (value + sold - bought - start) * rate } else { Decimal::ZERO },
            trades_mtm: (of_trades + sold - bought) * rate,
            month_mtm: (value - paid) * rate,
            exposure: value.abs() * rate,
            value: value * rate,
            cost: if net == 0 { Decimal::ZERO } else { paid * rate },
            bought: bought * rate,
            sold: sold * rate,
        });
        let no_start = basis.previous.is_none() && holding.carried != 0;
        let no_price = matches!(price, Some(ValuationPrice { from: PriceSource::OwnAverage, .. }));
        Self {
            price,
            in_doubt: no_start || no_price || (money.is_none() && !holding.is_empty()),
            money,
            sensitivity: sensitivity(net, basis, mark.greeks.as_ref()),
        }
    }
}

/// `None` when a rate or an option's Greeks are missing. Whatever is not an option moves one to one with its underlying.
fn sensitivity(net: i64, basis: &Basis, greeks: Option<&Greeks>) -> Option<Sensitivity> {
    if net == 0 {
        return Some(Sensitivity::default());
    }
    let units = Decimal::from(net) * basis.multiplier;
    if basis.kind != Kind::Option {
        return Some(Sensitivity { delta: units, ..Sensitivity::default() });
    }
    let greeks = greeks?;
    let rupees = units * basis.rupees_per_unit?;
    let times = |greek: f64, units: Decimal| Some((Decimal::from_f64(greek)? * units).round_dp(6));
    Some(Sensitivity {
        delta: times(greeks.delta, units)?,
        gamma: times(greeks.gamma, units)?,
        theta: times(greeks.theta, rupees)?,
        vega: times(greeks.vega, rupees)?,
    })
}

/// The sum over some positions. What is not known is left out of the sum, and counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub money: Money,
    pub sensitivity: Sensitivity,
    /// Positions with a price or a rate missing.
    pub in_doubt: u32,
    /// Options of which the Greeks are not known.
    pub without_greeks: u32,
}

impl From<&Figures> for Totals {
    fn from(f: &Figures) -> Self {
        Self {
            money: f.money.unwrap_or_default(),
            sensitivity: f.sensitivity.unwrap_or_default(),
            in_doubt: f.in_doubt.into(),
            without_greeks: f.sensitivity.is_none().into(),
        }
    }
}

macro_rules! each_figure {
    ($trait:ident, $method:ident, $op:tt) => {
        impl $trait<&Totals> for Totals {
            fn $method(&mut self, other: &Totals) {
                self.money.day_mtm $op other.money.day_mtm;
                self.money.trades_mtm $op other.money.trades_mtm;
                self.money.month_mtm $op other.money.month_mtm;
                self.money.exposure $op other.money.exposure;
                self.money.value $op other.money.value;
                self.money.cost $op other.money.cost;
                self.money.bought $op other.money.bought;
                self.money.sold $op other.money.sold;
                self.sensitivity.delta $op other.sensitivity.delta;
                self.sensitivity.gamma $op other.sensitivity.gamma;
                self.sensitivity.theta $op other.sensitivity.theta;
                self.sensitivity.vega $op other.sensitivity.vega;
                self.in_doubt $op other.in_doubt;
                self.without_greeks $op other.without_greeks;
            }
        }
    };
}

each_figure!(AddAssign, add_assign, +=);
each_figure!(SubAssign, sub_assign, -=);

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use market_data::VolatilityFrom;
    use rust_decimal::dec;

    use super::*;

    fn basis() -> Basis {
        Basis {
            multiplier: Decimal::ONE,
            rupees_per_unit: Some(Decimal::ONE),
            previous: Some(dec!(200)),
            open: true,
            kind: Kind::Future,
        }
    }

    fn at(price: Decimal) -> Mark {
        Mark { price: Some(ValuationPrice { price, from: PriceSource::LastTrade }), greeks: None }
    }

    /// 100 carried at 200, 50 bought at 204, 30 sold at 207.
    fn holding() -> Holding {
        Holding { contract: 1, carried: 100, bought: 50, sold: 30, bought_value: dec!(10200), sold_value: dec!(6210) }
    }

    fn only_carried() -> Holding {
        Holding { contract: 1, carried: 100, ..Holding::default() }
    }

    /// The 100 cost 190 each.
    const COST: Decimal = dec!(19000);

    fn money(f: &Figures) -> Money {
        f.money.expect("a rate is known")
    }

    #[test]
    fn the_worked_example_of_the_brief() {
        let f = Figures::new(&holding(), COST, &basis(), &at(dec!(210)));
        let expected = Money {
            day_mtm: dec!(1210),
            trades_mtm: dec!(210),
            month_mtm: dec!(2210),
            exposure: dec!(25200),
            value: dec!(25200),
            cost: dec!(22990),
            bought: dec!(10200),
            sold: dec!(6210),
        };
        assert_eq!((f.money, f.in_doubt), (Some(expected), false));
        assert_eq!(f.sensitivity.unwrap().delta, dec!(120));
    }

    #[test]
    fn m1_the_day_starts_from_the_previous_price_and_not_from_the_cost() {
        let m = money(&Figures::new(&only_carried(), COST, &basis(), &at(dec!(210))));
        assert_eq!((m.day_mtm, m.trades_mtm, m.month_mtm), (dec!(1000), dec!(0), dec!(2000)));
    }

    #[test]
    fn m1_without_a_previous_price_the_day_starts_from_the_cost_and_is_in_doubt() {
        let f = Figures::new(&holding(), COST, &Basis { previous: None, ..basis() }, &at(dec!(210)));
        assert_eq!((money(&f).day_mtm, money(&f).month_mtm, f.in_doubt), (dec!(2210), dec!(2210), true));
        let new_today = Holding { bought: 5, bought_value: dec!(1000), ..Holding::default() };
        let f = Figures::new(&new_today, Decimal::ZERO, &Basis { previous: None, ..basis() }, &at(dec!(210)));
        assert_eq!((money(&f).day_mtm, f.in_doubt), (dec!(50), false));
    }

    #[test]
    fn m2_the_month_keeps_what_was_booked_in_a_position_that_is_flat_now() {
        // 30 bought at 100 and sold at 110 earlier this month, nothing left
        let f = Figures::new(&Holding::default(), dec!(-300), &basis(), &Mark::default());
        let m = money(&f);
        assert_eq!((m.day_mtm, m.month_mtm, m.cost, f.in_doubt), (dec!(0), dec!(300), dec!(0), false));
    }

    #[test]
    fn m3_a_segment_that_is_closed_today_has_no_mtm_of_the_day() {
        let m = money(&Figures::new(&only_carried(), COST, &Basis { open: false, ..basis() }, &at(dec!(210))));
        assert_eq!((m.day_mtm, m.month_mtm, m.exposure), (dec!(0), dec!(2000), dec!(21000)));
    }

    #[test]
    fn a_gain_counts_with_the_multiplier_and_in_rupees() {
        let dollars = Basis { multiplier: dec!(1000), rupees_per_unit: Some(dec!(84)), ..basis() };
        let sold = Holding { contract: 1, sold: 2, sold_value: dec!(2.16), ..Holding::default() };
        let m = money(&Figures::new(&sold, Decimal::ZERO, &dollars, &at(dec!(1.07))));
        assert_eq!((m.day_mtm, m.exposure, m.value, m.cost), (dec!(1680), dec!(179760), dec!(-179760), dec!(-181440)));
    }

    #[test]
    fn v6_a_position_without_any_price_stands_at_its_own_average_and_is_in_doubt() {
        let nowhere = Basis { previous: None, ..basis() };
        let f = Figures::new(&holding(), COST, &nowhere, &Mark::default());
        let price = f.price.unwrap();
        assert_eq!((price.price, price.from), (dec!(191.583333), PriceSource::OwnAverage));
        let m = money(&f);
        assert_eq!((m.day_mtm, m.month_mtm, m.exposure, f.in_doubt), (dec!(0), dec!(0), dec!(22990), true));

        // sold out again within the day: the result is certain without any price
        let round =
            Holding { bought: 50, sold: 50, bought_value: dec!(100), sold_value: dec!(130), ..Holding::default() };
        let f = Figures::new(&round, Decimal::ZERO, &nowhere, &Mark::default());
        assert_eq!((money(&f).day_mtm, money(&f).trades_mtm, f.in_doubt), (dec!(30), dec!(30), false));
    }

    #[test]
    fn m4_without_a_rupee_rate_there_is_no_figure_in_rupees() {
        let f = Figures::new(&holding(), COST, &Basis { rupees_per_unit: None, ..basis() }, &at(dec!(210)));
        assert_eq!((f.money, f.in_doubt), (None, true));
    }

    #[test]
    fn an_option_has_its_greeks_times_the_quantity() {
        let option = Basis { kind: Kind::Option, multiplier: dec!(10), ..basis() };
        let greeks = Greeks {
            volatility: 0.12,
            volatility_from: VolatilityFrom::LastTrade,
            underlying_traded_today: true,
            delta: 0.5,
            gamma: 0.01,
            theta: -2.5,
            vega: 3.0,
            theoretical: dec!(210),
        };
        let sold = Holding { contract: 1, carried: -4, ..Holding::default() };
        let mark = Mark { greeks: Some(greeks), ..at(dec!(210)) };
        let f = Figures::new(&sold, Decimal::ZERO, &option, &mark);
        assert_eq!(money(&f).value, dec!(-8400));
        let expected = Sensitivity { delta: dec!(-20), gamma: dec!(-0.4), theta: dec!(100), vega: dec!(-120) };
        assert_eq!(f.sensitivity, Some(expected));

        let f = Figures::new(&sold, Decimal::ZERO, &option, &at(dec!(210)));
        assert_eq!((Totals::from(&f).in_doubt, Totals::from(&f).without_greeks), (0, 1));
    }

    #[test]
    fn a_contract_is_an_option_a_future_or_a_share() {
        let future = Identity::Future { symbol: "INDEX".into(), expiry: date(2026, 12, 29) };
        assert_eq!(Kind::of(&future), Kind::Future);
        assert_eq!(Kind::of(&Identity::Cash { symbol: "SHARE".into(), series: None }), Kind::Share);
    }
}
