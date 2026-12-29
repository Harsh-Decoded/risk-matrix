//! Delivery margin: options on shares end in a delivery of the shares, and the exchange asks for a growing part of the
//! shares' cash margin in the last days before it.

use std::collections::BTreeMap;

use jiff::civil::Date;
use kernel::Segment;
use reference::{Side, UnderlyingKind};
use rust_decimal::{Decimal, dec};

use crate::domain::basis::{Basis, Kind, On};
use crate::domain::margin::Prices;
use crate::domain::span::paise;

/// Percent of the cash margin on the expiry day, with one trading day to go, and so on. The first step asks for more than
/// the second; the owner chose the steps as they are.
const STEPS: [Decimal; 6] = [dec!(100), dec!(80), dec!(60), dec!(40), dec!(20), dec!(25)];

/// How many trading days before the expiry the margin starts.
pub const LOOKS_AHEAD: usize = STEPS.len() - 1;

/// One position in an expiry of a share. `size` is negative when sold.
#[derive(Debug, Clone, Copy)]
pub struct Deliverable {
    pub size: Decimal,
    /// Call or put, and the strike. `None` for a future.
    pub option: Option<(Side, Decimal)>,
}

/// The part of the cash margin that is due with this many trading days to go. `None` when it is too early.
pub fn step(trading_days_left: usize) -> Option<Decimal> {
    STEPS.get(trading_days_left).copied()
}

/// What a client's futures and options on one share come to when they expire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub expiry: Date,
    pub trading_days_left: usize,
    /// `None` while the share has no price.
    pub shares: Option<Shares>,
    pub price: Option<Decimal>,
    /// The cash margin of the share, and how much of that is due by now, both in percent.
    pub rate: Option<Decimal>,
    pub step: Decimal,
    /// `None` without the price or the rate.
    pub margin: Option<Decimal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shares {
    /// Those that the client gets, below zero when the client has to deliver them.
    pub net: Decimal,
    /// Those that the client has to pay margin for: of the bought options that are in the money, as far as other
    /// positions of the same expiry do not deliver the other way.
    pub charged: Decimal,
}

pub fn shares(price: Decimal, positions: &[Deliverable]) -> Shares {
    let (mut bought_options, mut net) = (Decimal::ZERO, Decimal::ZERO);
    for Deliverable { size, option } in positions {
        // a call brings its buyer shares, a put takes them away
        net += match option {
            None => *size,
            Some((Side::Call, strike)) if *strike < price => *size,
            Some((Side::Put, strike)) if *strike > price => -*size,
            Some(_) => continue,
        };
        if option.is_some() && size.is_sign_positive() {
            bought_options += *size;
        }
    }
    Shares { net, charged: bought_options.min(net.abs()) }
}

/// What futures and options on shares come to, once their expiry is near. The margins ask only about those with bought
/// options, because the others need none.
pub fn deliveries(
    basis: &Basis,
    positions: impl IntoIterator<Item = (i64, i64)>,
    prices: &impl Prices,
) -> Vec<(Segment, i64, Delivery)> {
    let mut expiries: BTreeMap<(&'static str, i64, Date), (Segment, Vec<Deliverable>)> = BTreeMap::new();
    for (contract, quantity) in positions.into_iter().filter(|(_, quantity)| *quantity != 0) {
        let Some(linked) = basis.contract(contract) else { continue };
        let Kind::Derivative(terms) = &linked.kind else { continue };
        if terms.kind == UnderlyingKind::Share {
            let size = Decimal::from(quantity) * linked.multiplier;
            let key = (linked.segment.code(), linked.underlying, terms.expiry);
            let (_, all) = expiries.entry(key).or_insert_with(|| (linked.segment, Vec::new()));
            all.push(Deliverable { size, option: terms.option });
        }
    }
    let delivery = |((_, underlying, expiry), (segment, positions)): (_, (Segment, Vec<Deliverable>))| {
        let day = basis.segments[&segment].date(On::Today)?;
        Some((segment, underlying, due(basis, segment, day, (underlying, expiry), &positions, prices)?))
    };
    expiries.into_iter().filter_map(delivery).collect()
}

/// `None` while the expiry is not near.
pub fn due(
    basis: &Basis,
    segment: Segment,
    day: Date,
    (underlying, expiry): (i64, Date),
    positions: &[Deliverable],
    prices: &impl Prices,
) -> Option<Delivery> {
    let trading_days_left = basis.segments[&segment].trading_days_left(day, expiry)?;
    let step = step(trading_days_left)?;
    let (rate, price) = (basis.share_rate(underlying), prices.of_underlying(underlying));
    let shares = price.map(|price| shares(price, positions));
    let value = shares.zip(price).map(|(shares, price)| shares.charged * price);
    let margin = value.zip(rate).map(|(v, rate)| paise(v * rate / Decimal::ONE_HUNDRED * step / Decimal::ONE_HUNDRED));
    Some(Delivery { expiry, trading_days_left, shares, price, rate, step, margin })
}

#[cfg(test)]
mod tests {
    use reference::Side::{Call, Put};

    use super::*;
    use crate::domain::made_up::{Day, FEB, JAN, SharePrice};

    fn charged(price: Decimal, positions: &[Deliverable]) -> Decimal {
        shares(price, positions).charged
    }

    fn future(size: i64) -> Deliverable {
        Deliverable { size: size.into(), option: None }
    }

    fn option(size: i64, side: Side, strike: Decimal) -> Deliverable {
        Deliverable { size: size.into(), option: Some((side, strike)) }
    }

    #[test]
    fn r9_the_part_starts_five_trading_days_before_expiry_and_ends_at_the_whole() {
        let steps: Vec<_> = (0..7).map(step).collect();
        let percent = |n: i64| Some(Decimal::from(n));
        assert_eq!(steps, [percent(100), percent(80), percent(60), percent(40), percent(20), percent(25), None]);
    }

    #[test]
    fn r9_only_bought_options_in_the_money_need_it() {
        let price = dec!(1000);
        assert_eq!(charged(price, &[option(500, Side::Call, dec!(950))]), dec!(500));
        assert_eq!(charged(price, &[option(500, Side::Put, dec!(1050))]), dec!(500));
        assert_eq!(charged(price, &[option(500, Side::Call, dec!(1000))]), dec!(0), "at the money");
        assert_eq!(charged(price, &[option(500, Side::Put, dec!(950))]), dec!(0));
        assert_eq!(charged(price, &[option(-500, Side::Call, dec!(950))]), dec!(0));
        assert_eq!(charged(price, &[future(500)]), dec!(0));
    }

    #[test]
    fn r9_what_delivers_the_other_way_is_set_off() {
        let price = dec!(1000);
        let call = option(500, Side::Call, dec!(950));
        assert_eq!(charged(price, &[call, future(-500)]), dec!(0));
        assert_eq!(charged(price, &[call, future(-300)]), dec!(200));
        assert_eq!(charged(price, &[call, option(500, Side::Put, dec!(1050))]), dec!(0));
        assert_eq!(charged(price, &[call, future(500)]), dec!(500), "the future pays its own margins");
    }

    #[test]
    fn what_comes_and_goes_at_the_expiry_is_known_without_any_margin() {
        let price = dec!(1000);
        assert_eq!(shares(price, &[future(-300), option(-500, Side::Call, dec!(950))]).net, dec!(-800));
        assert_eq!(shares(price, &[option(500, Side::Put, dec!(1050))]).net, dec!(-500), "a put sells the shares");
        assert_eq!(shares(price, &[option(-500, Side::Put, dec!(1050)), future(100)]).net, dec!(600));
        assert_eq!(shares(price, &[option(-500, Side::Call, dec!(1100))]).net, dec!(0));
    }

    #[test]
    fn what_ends_in_shares_is_listed_from_five_trading_days_before_the_expiry() {
        let mut day = Day::new(jiff::civil::date(2027, 1, 25));
        day.holiday(jiff::civil::date(2027, 1, 26));
        day.share("ALPHA", Some(dec!(12.5)));
        let call = day.option(Segment::NseFo, "ALPHA", JAN, Call, dec!(900));
        let put = day.option(Segment::NseFo, "ALPHA", JAN, Put, dec!(900));
        let future = day.future(Segment::NseFo, "ALPHA", JAN);
        let later = day.future(Segment::NseFo, "ALPHA", FEB);
        let of =
            |positions: &[(i64, i64)]| deliveries(&day.basis(), positions.iter().copied(), &SharePrice(dec!(1000)));
        let one = |positions: &[(i64, i64)]| of(positions).pop().map(|(_, _, due)| (due.shares.unwrap(), due.margin));
        let shares = |net: i64, charged: i64| Shares { net: net.into(), charged: charged.into() };
        assert_eq!(one(&[(call, 100), (later, 50)]), Some((shares(100, 100), Some(dec!(7500)))));
        assert_eq!(one(&[(future, -300), (put, 10)]), Some((shares(-300, 0), Some(dec!(0)))));
        assert!(of(&[(later, 100)]).is_empty());
    }
}
