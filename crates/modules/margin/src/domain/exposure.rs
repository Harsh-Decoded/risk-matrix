//! Exposure margin: a flat share of the value of a position, on top of SPAN, for losses beyond the scenarios.

use std::collections::VecDeque;

use jiff::{Span, civil::Date};
use reference::{Side, UnderlyingKind};
use rust_decimal::{Decimal, dec};

use crate::domain::span::whole_rupees;

/// Shares of the value, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExposureRate {
    pub future: Decimal,
    /// For futures that offset a future of another expiry.
    pub spread: Decimal,
    pub sold_option: Decimal,
    /// For a sold option whose strike is far from the price. `None` when the exchange's file does not say.
    pub far_option: Option<Decimal>,
}

impl ExposureRate {
    /// What the exchanges ask for every index. Their daily files list only shares.
    pub const INDEX: Self =
        Self { future: dec!(2), spread: dec!(2), sold_option: dec!(2), far_option: Some(FAR_INDEX_OPTION) };
}

const FAR_INDEX_OPTION: Decimal = dec!(3);
/// For index options that expire in more than nine months.
const LONG_INDEX_OPTION: Decimal = dec!(5);
const LONG_MONTHS: i64 = 9;
/// Added on the day an index option expires.
const INDEX_OPTION_ON_ITS_LAST_DAY: Decimal = dec!(2);
/// How far from the underlying's close a strike has to be, in percent of the close.
const FAR_FROM_INDEX: Decimal = dec!(10);
const FAR_FROM_SHARE: Decimal = dec!(30);
/// A future that is offset pays on one third of the value of the farther expiry.
const SPREAD_PART: Decimal = dec!(3);

/// What the exchange publishes for selling one single option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    pub percent: Decimal,
    /// The day that the list is made for. What it adds on an option's last day is in it only when that is the day.
    pub day: Date,
}

/// One position of an underlying. `size` is the quantity times the multiplier, and is negative when sold.
#[derive(Debug, Clone, Copy)]
pub struct Exposed {
    pub size: Decimal,
    pub expiry: Date,
    /// The closing price of the contract.
    pub price: Decimal,
    pub underlying_price: Decimal,
    /// Call or put, and the strike.
    pub option: Option<(Side, Decimal)>,
    /// Of the exchange's list, which has the last word.
    pub listed: Option<Listed>,
}

impl Exposed {
    /// Whether it is an option with a strike so far from the price that the exchanges ask for more.
    fn is_far(&self, kind: UnderlyingKind) -> bool {
        let Some((side, strike)) = self.option else { return false };
        let far = match kind {
            UnderlyingKind::Index => FAR_FROM_INDEX,
            UnderlyingKind::Share => FAR_FROM_SHARE,
            UnderlyingKind::Commodity | UnderlyingKind::Currency => return false,
        };
        let out_of_the_money = match side {
            Side::Call => strike - self.underlying_price,
            Side::Put => self.underlying_price - strike,
        };
        out_of_the_money * Decimal::ONE_HUNDRED > self.underlying_price * far
    }

    /// Whether the rate that a sold option needs is not known. It is then charged the normal one, which is too low.
    pub fn lacks_a_rate(&self, rate: &ExposureRate, kind: UnderlyingKind) -> bool {
        rate.far_option.is_none() && self.listed.is_none() && self.is_far(kind)
    }
}

/// The exposure margin of all positions of one underlying. The clearing corporations count each part in whole rupees.
pub fn exposure(rate: &ExposureRate, kind: UnderlyingKind, today: Date, positions: &[Exposed]) -> Decimal {
    let sold_options = positions.iter().filter(|p| p.size.is_sign_negative()).filter_map(|p| {
        let percent = option_percent(rate, kind, today, p)?;
        Some(part(p.size, p.underlying_price, percent))
    });
    let mut futures: Vec<&Exposed> = positions.iter().filter(|p| p.option.is_none()).collect();
    futures.sort_by_key(|p| p.expiry);
    sold_options.sum::<Decimal>() + futures_margin(rate, today, &futures)
}

fn part(size: Decimal, price: Decimal, percent: Decimal) -> Decimal {
    whole_rupees(size.abs() * price * percent / Decimal::ONE_HUNDRED)
}

/// `None` for a future.
fn option_percent(rate: &ExposureRate, kind: UnderlyingKind, today: Date, position: &Exposed) -> Option<Decimal> {
    position.option?;
    let is_index = kind == UnderlyingKind::Index;
    let on_its_last_day =
        if is_index && position.expiry == today { INDEX_OPTION_ON_ITS_LAST_DAY } else { Decimal::ZERO };
    if let Some(Listed { percent, day }) = position.listed {
        return Some(if day == today { percent } else { percent + on_its_last_day });
    }
    let mut percent = rate.sold_option;
    if let Some(far) = rate.far_option.filter(|_| position.is_far(kind)) {
        percent = percent.max(far);
    }
    let long_from = today.saturating_add(Span::new().months(LONG_MONTHS));
    if is_index && position.expiry > long_from {
        percent = percent.max(LONG_INDEX_OPTION);
    }
    Some(percent + on_its_last_day)
}

/// `futures` stand in the order of their expiry. Bought and sold ones offset each other, the nearest first, except on
/// their last day.
fn futures_margin(rate: &ExposureRate, today: Date, futures: &[&Exposed]) -> Decimal {
    let mut margin = Decimal::ZERO;
    // what is still without a partner: size and price, all on one side of the market
    let mut open: VecDeque<(Decimal, Decimal)> = VecDeque::new();
    for future in futures {
        let mut size = future.size;
        if future.expiry <= today {
            margin += part(size, future.price, rate.future);
            continue;
        }
        while let Some((nearer, _)) = open.front_mut() {
            if size.is_zero() || nearer.is_sign_positive() == size.is_sign_positive() {
                break;
            }
            let offset = nearer.abs().min(size.abs());
            margin += part(offset, future.price, rate.spread / SPREAD_PART);
            *nearer += if size.is_sign_positive() { offset } else { -offset };
            size -= if size.is_sign_positive() { offset } else { -offset };
            if nearer.is_zero() {
                open.pop_front();
            }
        }
        if !size.is_zero() {
            open.push_back((size, future.price));
        }
    }
    margin + open.into_iter().map(|(size, price)| part(size, price, rate.future)).sum::<Decimal>()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const TODAY: Date = date(2027, 1, 4);
    const JAN: Date = date(2027, 1, 28);
    const FEB: Date = date(2027, 2, 25);
    const SHARE: ExposureRate =
        ExposureRate { future: dec!(3.5), spread: dec!(3.5), sold_option: dec!(3.5), far_option: Some(dec!(5.25)) };

    fn future(size: i64, expiry: Date, price: Decimal) -> Exposed {
        Exposed { size: size.into(), expiry, price, underlying_price: dec!(1000), option: None, listed: None }
    }

    fn option(size: i64, expiry: Date, side: Side, strike: Decimal) -> Exposed {
        Exposed { option: Some((side, strike)), ..future(size, expiry, dec!(20)) }
    }

    fn share(positions: &[Exposed]) -> Decimal {
        exposure(&SHARE, UnderlyingKind::Share, TODAY, positions)
    }

    fn index(positions: &[Exposed]) -> Decimal {
        exposure(&ExposureRate::INDEX, UnderlyingKind::Index, TODAY, positions)
    }

    #[test]
    fn r5_futures_pay_on_their_value_and_sold_options_on_that_of_the_underlying() {
        assert_eq!(share(&[future(500, JAN, dec!(1010))]), dec!(17675));
        assert_eq!(share(&[future(-500, JAN, dec!(1010))]), dec!(17675));
        assert_eq!(share(&[option(-500, JAN, Side::Call, dec!(1050))]), dec!(17500));
    }

    #[test]
    fn r5_bought_options_pay_nothing() {
        assert_eq!(share(&[option(500, JAN, Side::Call, dec!(1050))]), dec!(0));
    }

    #[test]
    fn r5_a_calendar_spread_pays_on_a_third_of_the_far_month() {
        // 1020 x 500 x 3.5 % / 3
        let far = dec!(5950);
        assert_eq!(share(&[future(500, JAN, dec!(1010)), future(-500, FEB, dec!(1020))]), far);
        // 200 more in the near month have no partner
        let more = dec!(1010) * dec!(200) * dec!(0.035);
        assert_eq!(share(&[future(-500, FEB, dec!(1020)), future(700, JAN, dec!(1010))]), far + more);
        // the same side offsets nothing
        let both = [future(100, JAN, dec!(1000)), future(100, FEB, dec!(1000))];
        assert_eq!(share(&both), dec!(7000));
    }

    #[test]
    fn r4_a_future_on_its_last_day_offsets_nothing() {
        let positions = [future(500, TODAY, dec!(1000)), future(-500, FEB, dec!(1000))];
        assert_eq!(share(&positions), dec!(35000));
    }

    #[test]
    fn r5_sold_options_far_from_the_price_pay_more() {
        assert_eq!(share(&[option(-100, JAN, Side::Call, dec!(1300))]), dec!(3500), "30 % away is not yet far");
        assert_eq!(share(&[option(-100, JAN, Side::Call, dec!(1301))]), dec!(5250));
        assert_eq!(share(&[option(-100, JAN, Side::Put, dec!(690))]), dec!(5250));
        assert_eq!(share(&[option(-100, JAN, Side::Put, dec!(1400))]), dec!(3500), "in the money");
        assert_eq!(index(&[option(-100, JAN, Side::Put, dec!(890))]), dec!(3000));
        assert_eq!(index(&[option(-100, date(2027, 12, 30), Side::Call, dec!(1000))]), dec!(5000));
    }

    #[test]
    fn r5_the_exchange_s_own_percent_for_an_option_has_the_last_word() {
        let listed = Some(Listed { percent: dec!(4.25), day: TODAY });
        let listed = |size| Exposed { listed, ..option(size, JAN, Side::Call, dec!(1301)) };
        assert_eq!((share(&[listed(-100)]), share(&[listed(100)])), (dec!(4250), dec!(0)));
    }

    #[test]
    fn r6_index_options_sold_pay_two_percent_more_on_their_last_day() {
        assert_eq!(index(&[option(-100, TODAY, Side::Call, dec!(1000))]), dec!(4000));
        assert_eq!(index(&[option(100, TODAY, Side::Call, dec!(1000))]), dec!(0));
        assert_eq!(share(&[option(-100, TODAY, Side::Call, dec!(1000))]), dec!(3500));
    }

    #[test]
    fn r6_a_list_made_for_another_day_does_not_have_the_two_percent_yet() {
        let pays = |day, expiry| {
            let listed = Some(Listed { percent: dec!(3), day });
            index(&[Exposed { listed, ..option(-100, expiry, Side::Call, dec!(1200)) }])
        };
        let before = TODAY.yesterday().unwrap();
        assert_eq!((pays(TODAY, TODAY), pays(before, TODAY), pays(before, JAN)), (dec!(3000), dec!(5000), dec!(3000)));
    }
}
