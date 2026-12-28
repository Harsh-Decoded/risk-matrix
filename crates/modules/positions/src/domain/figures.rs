//! What a position is worth and what it gained, and sums of that. Money is in rupees.

use std::ops::{AddAssign, SubAssign};

use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;

use crate::domain::book::Holding;
use crate::domain::market::Greeks;
use crate::domain::price::ValuationPrice;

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
    pub is_option: bool,
}

/// What all positions in one contract share until the next price.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mark {
    pub price: Option<ValuationPrice>,
    pub greeks: Option<Greeks>,
}

/// Amounts since the start of the month that the opening positions brought along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Carried {
    pub bought_amount: Decimal,
    pub sold_amount: Decimal,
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

/// Of one position. `None` is a figure that cannot be known, because a price or a rate is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Figures {
    pub day_mtm: Option<Decimal>,
    /// Of today's trades alone.
    pub trades_mtm: Option<Decimal>,
    /// Since the start of the month.
    pub month_mtm: Option<Decimal>,
    pub exposure: Option<Decimal>,
    /// What the options are worth: above zero when bought, below when sold.
    pub premium: Option<Decimal>,
    /// Bought and sold today together.
    pub turnover: Option<Decimal>,
    pub sensitivity: Option<Sensitivity>,
}

impl Figures {
    /// Of a position without any quantity: nothing, and that is certain.
    pub fn flat() -> Self {
        let nothing = Some(Decimal::ZERO);
        Self {
            day_mtm: nothing,
            trades_mtm: nothing,
            month_mtm: nothing,
            exposure: nothing,
            premium: nothing,
            turnover: nothing,
            sensitivity: Some(Sensitivity::default()),
        }
    }

    pub fn new(holding: &Holding, carried: Carried, basis: &Basis, mark: &Mark) -> Self {
        let point = basis.rupees_per_unit.map(|rate| rate * basis.multiplier);
        let rupees = |value: Option<Decimal>| Some(value? * point?);
        // a price is needed only for a quantity that is there
        let worth = |quantity: i64, price: Option<Decimal>| match quantity {
            0 => Some(Decimal::ZERO),
            _ => price.map(|p| p * Decimal::from(quantity)),
        };
        let price = mark.price.map(|p| p.price);
        let net = holding.net();
        let from_trades = holding.sold_value - holding.bought_value;
        let day = || Some(from_trades + worth(net, price)? - worth(holding.carried, basis.previous)?);
        let since_opening = rupees(worth(net, price).map(|w| w + from_trades));
        Self {
            day_mtm: if basis.open { rupees(day()) } else { Some(Decimal::ZERO) },
            trades_mtm: rupees(worth(holding.bought - holding.sold, price).map(|w| w + from_trades)),
            month_mtm: since_opening.map(|m| m + carried.sold_amount - carried.bought_amount),
            exposure: rupees(worth(net.abs(), price)),
            premium: if basis.is_option { rupees(worth(net, price)) } else { Some(Decimal::ZERO) },
            turnover: rupees(Some(holding.bought_value + holding.sold_value)),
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
    if !basis.is_option {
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

/// The sum over some positions. A figure that is not known is left out of the sum, and counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub day_mtm: Decimal,
    pub trades_mtm: Decimal,
    pub month_mtm: Decimal,
    pub exposure: Decimal,
    pub premium: Decimal,
    pub turnover: Decimal,
    pub sensitivity: Sensitivity,
    /// Positions of which a money figure is not known.
    pub without_price: u32,
    /// Options of which the Greeks are not known.
    pub without_greeks: u32,
}

impl From<&Figures> for Totals {
    fn from(f: &Figures) -> Self {
        let money = [f.day_mtm, f.trades_mtm, f.month_mtm, f.exposure, f.premium, f.turnover];
        Self {
            day_mtm: f.day_mtm.unwrap_or_default(),
            trades_mtm: f.trades_mtm.unwrap_or_default(),
            month_mtm: f.month_mtm.unwrap_or_default(),
            exposure: f.exposure.unwrap_or_default(),
            premium: f.premium.unwrap_or_default(),
            turnover: f.turnover.unwrap_or_default(),
            sensitivity: f.sensitivity.unwrap_or_default(),
            without_price: money.iter().any(Option::is_none).into(),
            without_greeks: f.sensitivity.is_none().into(),
        }
    }
}

macro_rules! each_figure {
    ($trait:ident, $method:ident, $op:tt) => {
        impl $trait<&Totals> for Totals {
            fn $method(&mut self, other: &Totals) {
                self.day_mtm $op other.day_mtm;
                self.trades_mtm $op other.trades_mtm;
                self.month_mtm $op other.month_mtm;
                self.exposure $op other.exposure;
                self.premium $op other.premium;
                self.turnover $op other.turnover;
                self.sensitivity.delta $op other.sensitivity.delta;
                self.sensitivity.gamma $op other.sensitivity.gamma;
                self.sensitivity.theta $op other.sensitivity.theta;
                self.sensitivity.vega $op other.sensitivity.vega;
                self.without_price $op other.without_price;
                self.without_greeks $op other.without_greeks;
            }
        }
    };
}

each_figure!(AddAssign, add_assign, +=);
each_figure!(SubAssign, sub_assign, -=);

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::domain::price::PriceSource;

    fn basis() -> Basis {
        Basis {
            multiplier: Decimal::ONE,
            rupees_per_unit: Some(Decimal::ONE),
            previous: Some(dec!(200)),
            open: true,
            is_option: false,
        }
    }

    fn at(price: Decimal) -> Mark {
        Mark { price: Some(ValuationPrice { price, from: PriceSource::LastTrade }), greeks: None }
    }

    /// 100 carried at 200, 50 bought at 204, 30 sold at 207.
    fn holding() -> Holding {
        Holding { contract: 1, carried: 100, bought: 50, sold: 30, bought_value: dec!(10200), sold_value: dec!(6210) }
    }

    /// The 100 cost 190 each.
    const CARRIED: Carried = Carried { bought_amount: dec!(19000), sold_amount: dec!(0) };

    #[test]
    fn the_worked_example_of_the_brief() {
        let f = Figures::new(&holding(), CARRIED, &basis(), &at(dec!(210)));
        assert_eq!(f.day_mtm, Some(dec!(1210)));
        assert_eq!(f.trades_mtm, Some(dec!(210)));
        assert_eq!(f.month_mtm, Some(dec!(2210)));
        assert_eq!(f.exposure, Some(dec!(25200)));
        assert_eq!(f.turnover, Some(dec!(16410)));
        assert_eq!(f.premium, Some(dec!(0)));
        assert_eq!(f.sensitivity.unwrap().delta, dec!(120));
    }

    #[test]
    fn m1_the_day_starts_from_the_previous_price_and_not_from_the_cost() {
        let only_carried = Holding { contract: 1, carried: 100, ..Holding::default() };
        let f = Figures::new(&only_carried, CARRIED, &basis(), &at(dec!(210)));
        assert_eq!((f.day_mtm, f.trades_mtm), (Some(dec!(1000)), Some(dec!(0))));
    }

    #[test]
    fn m2_the_month_keeps_what_was_booked_in_a_position_that_is_flat_now() {
        // 30 bought at 100 and sold at 110 earlier this month, nothing left
        let booked = Carried { bought_amount: dec!(3000), sold_amount: dec!(3300) };
        let f = Figures::new(&Holding::default(), booked, &basis(), &Mark::default());
        assert_eq!((f.day_mtm, f.month_mtm), (Some(dec!(0)), Some(dec!(300))));
    }

    #[test]
    fn m3_a_segment_that_is_closed_today_has_no_mtm_of_the_day() {
        let closed = Basis { open: false, ..basis() };
        let only_carried = Holding { contract: 1, carried: 100, ..Holding::default() };
        let f = Figures::new(&only_carried, CARRIED, &closed, &at(dec!(210)));
        assert_eq!((f.day_mtm, f.month_mtm, f.exposure), (Some(dec!(0)), Some(dec!(2000)), Some(dec!(21000))));
    }

    #[test]
    fn a_gain_counts_with_the_multiplier_and_in_rupees() {
        let dollars = Basis { multiplier: dec!(1000), rupees_per_unit: Some(dec!(84)), ..basis() };
        let sold = Holding { contract: 1, sold: 2, sold_value: dec!(2.16), ..Holding::default() };
        let f = Figures::new(&sold, Carried::default(), &dollars, &at(dec!(1.07)));
        assert_eq!(f.day_mtm, Some(dec!(1680)));
        assert_eq!(f.exposure, Some(dec!(179760)));
    }

    #[test]
    fn c5_a_position_without_a_price_shows_no_mtm_and_is_counted() {
        let f = Figures::new(&holding(), CARRIED, &basis(), &Mark::default());
        assert_eq!((f.day_mtm, f.trades_mtm, f.month_mtm, f.exposure), (None, None, None, None));
        assert_eq!(f.turnover, Some(dec!(16410)));
        assert_eq!(Totals::from(&f).without_price, 1);

        // sold out again within the day: the result is certain without any price
        let round =
            Holding { bought: 50, sold: 50, bought_value: dec!(100), sold_value: dec!(130), ..Holding::default() };
        let f = Figures::new(&round, Carried::default(), &basis(), &Mark::default());
        assert_eq!((f.day_mtm, Totals::from(&f).without_price), (Some(dec!(30)), 0));
    }

    #[test]
    fn c5_only_the_mtm_of_the_day_is_missing_when_only_the_previous_price_is() {
        let unknown = Basis { previous: None, ..basis() };
        let f = Figures::new(&holding(), CARRIED, &unknown, &at(dec!(210)));
        assert_eq!((f.day_mtm, f.trades_mtm, f.month_mtm), (None, Some(dec!(210)), Some(dec!(2210))));
        assert_eq!(Totals::from(&f).without_price, 1);
    }

    #[test]
    fn m4_without_a_rupee_rate_there_is_no_figure_in_rupees() {
        let f = Figures::new(&holding(), CARRIED, &Basis { rupees_per_unit: None, ..basis() }, &at(dec!(210)));
        assert_eq!((f.day_mtm, f.exposure, f.turnover), (None, None, None));
    }

    #[test]
    fn an_option_has_a_premium_and_its_greeks_times_the_quantity() {
        let option = Basis { is_option: true, multiplier: dec!(10), ..basis() };
        let greeks = Greeks { delta: 0.5, gamma: 0.01, theta: -2.5, vega: 3.0, ..Greeks::default() };
        let sold = Holding { contract: 1, carried: -4, ..Holding::default() };
        let mark = Mark { greeks: Some(greeks), ..at(dec!(210)) };
        let f = Figures::new(&sold, Carried::default(), &option, &mark);
        assert_eq!(f.premium, Some(dec!(-8400)));
        let expected = Sensitivity { delta: dec!(-20), gamma: dec!(-0.4), theta: dec!(100), vega: dec!(-120) };
        assert_eq!(f.sensitivity, Some(expected));

        let f = Figures::new(&sold, Carried::default(), &option, &at(dec!(210)));
        assert_eq!((Totals::from(&f).without_price, Totals::from(&f).without_greeks), (0, 1));
    }
}
