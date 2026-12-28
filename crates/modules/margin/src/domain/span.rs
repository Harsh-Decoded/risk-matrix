//! SPAN: what a set of positions can lose in one day, as the exchanges' published method works it out.
//!
//! For each commodity:
//! 1. scan risk: the largest total loss over the 16 scenarios, never below zero;
//! 2. plus the charge for spreads between expiries, because the scenarios move all expiries alike;
//! 3. less the credit for spreads with other commodities, where the file has them;
//! 4. at least the short option minimum;
//! 5. less the net value of the options: what the bought ones would bring and the sold ones would cost.

use std::collections::BTreeMap;

use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::domain::risk_file::{Commodity, CommoditySpread, ContractRisk, LegSide, MonthSpread, SCENARIOS};

/// A position in one contract. `units` are counted as the file counts them, and are negative when sold.
#[derive(Debug, Clone, Copy)]
pub struct Position<'a> {
    pub risk: &'a ContractRisk,
    pub units: Decimal,
}

/// Every step of the SPAN margin of one commodity, in rupees.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub commodity: usize,
    pub scan_risk: Decimal,
    /// The scenario of the scan risk, counted from 1. `None` when no scenario loses.
    pub worst_scenario: Option<usize>,
    pub month_spread_charge: Decimal,
    pub commodity_credit: Decimal,
    pub short_option_minimum: Decimal,
    pub net_option_value: Decimal,
    /// Below zero when the options are worth more than the risk. It then lowers the margin of other commodities.
    pub margin: Decimal,
}

/// The SPAN margin of `positions`, one entry per commodity, in the order of the file.
pub fn span(commodities: &[Commodity], spreads: &[CommoditySpread], positions: &[Position<'_>]) -> Vec<Span> {
    let mut books: BTreeMap<usize, Book> = BTreeMap::new();
    for position in positions.iter().filter(|p| !p.units.is_zero()) {
        books.entry(position.risk.commodity).or_default().add(position);
    }
    for (at, book) in &mut books {
        book.month_spread_charge = month_spread_charge(&commodities[*at].spreads, &mut book.deltas.clone());
    }
    give_credits(spreads, &mut books);
    books.into_iter().map(|(at, book)| book.finish(at, &commodities[at])).collect()
}

/// What the positions of one commodity add up to.
#[derive(Debug, Default)]
struct Book {
    losses: [Decimal; SCENARIOS],
    deltas: BTreeMap<Date, Decimal>,
    sold_options: Decimal,
    net_option_value: Decimal,
    /// Something other than bought options is in it.
    can_owe: bool,
    month_spread_charge: Decimal,
    commodity_credit: Decimal,
}

impl Book {
    fn add(&mut self, position: &Position<'_>) {
        let Position { risk, units } = position;
        for (sum, loss) in self.losses.iter_mut().zip(&risk.losses) {
            *sum += *units * *loss;
        }
        *self.deltas.entry(risk.month).or_default() += *units * risk.delta;
        let sold = units.is_sign_negative();
        self.can_owe |= sold || risk.option.is_none();
        if risk.option.is_some() {
            self.net_option_value += *units * risk.value * risk.factor;
            if sold {
                self.sold_options += units.abs();
            }
        }
    }

    /// The largest loss and its place among the scenarios.
    fn worst(&self) -> Option<(usize, Decimal)> {
        let mut worst = None;
        for (at, loss) in self.losses.iter().enumerate() {
            if *loss > worst.map_or(Decimal::ZERO, |(_, most)| most) {
                worst = Some((at, *loss));
            }
        }
        worst
    }

    /// The part of the scan risk that comes from the price alone, for one unit of net delta. Two scenarios share each
    /// price move, one with rising and one with falling volatility, so their mean leaves volatility out. The first two
    /// have no price move: their mean is what the passing of a day costs.
    fn price_risk_per_delta(&self) -> Decimal {
        let net: Decimal = self.deltas.values().sum();
        let Some((at, _)) = self.worst() else { return Decimal::ZERO };
        if net.is_zero() {
            return Decimal::ZERO;
        }
        let mean = |pair: usize| (self.losses[pair] + self.losses[pair + 1]) / Decimal::TWO;
        // the last two are extreme moves up and down, which have no partner
        let without_volatility = if at < SCENARIOS - 2 { mean(at - at % 2) } else { self.losses[at] };
        ((without_volatility - mean(0)) / net).abs()
    }

    fn finish(self, commodity: usize, rules: &Commodity) -> Span {
        let worst = self.worst();
        let scan_risk = worst.map_or(Decimal::ZERO, |(_, loss)| loss);
        let short_option_minimum = self.sold_options * rules.short_option_minimum;
        let risk = (scan_risk + self.month_spread_charge - self.commodity_credit).max(short_option_minimum);
        // whoever only holds bought options can lose no more than their value
        let risk = if self.can_owe { risk } else { risk.min(self.net_option_value) };
        Span {
            commodity,
            scan_risk,
            worst_scenario: worst.map(|(at, _)| at + 1),
            month_spread_charge: self.month_spread_charge,
            commodity_credit: self.commodity_credit,
            short_option_minimum,
            net_option_value: self.net_option_value,
            margin: risk - self.net_option_value,
        }
    }
}

/// Forms the spreads in the exchange's order and uses up the deltas they take.
fn month_spread_charge(spreads: &[MonthSpread], deltas: &mut BTreeMap<Date, Decimal>) -> Decimal {
    let mut charge = Decimal::ZERO;
    for spread in spreads {
        let [first, second] = &spread.legs;
        let opposite = first.side != second.side;
        for first_is_bought in [true, false] {
            let second_is_bought = first_is_bought != opposite;
            let count = (available(deltas, first.from, first.to, first_is_bought) / first.ratio)
                .min(available(deltas, second.from, second.to, second_is_bought) / second.ratio);
            if count.is_zero() {
                continue;
            }
            take(deltas, first.from, first.to, first_is_bought, count * first.ratio);
            take(deltas, second.from, second.to, second_is_bought, count * second.ratio);
            charge += count * spread.charge;
        }
    }
    charge
}

fn is_on_side(delta: Decimal, bought: bool) -> bool {
    !delta.is_zero() && delta.is_sign_positive() == bought
}

fn available(deltas: &BTreeMap<Date, Decimal>, from: Date, to: Date, bought: bool) -> Decimal {
    if from > to {
        return Decimal::ZERO;
    }
    deltas.range(from..=to).map(|(_, d)| *d).filter(|d| is_on_side(*d, bought)).map(|d| d.abs()).sum()
}

/// Takes `amount` from the nearest expiries first.
fn take(deltas: &mut BTreeMap<Date, Decimal>, from: Date, to: Date, bought: bool, mut amount: Decimal) {
    for (_, delta) in deltas.range_mut(from..=to).filter(|(_, d)| is_on_side(**d, bought)) {
        let part = amount.min(delta.abs());
        *delta -= if bought { part } else { -part };
        amount -= part;
    }
}

fn give_credits(spreads: &[CommoditySpread], books: &mut BTreeMap<usize, Book>) {
    let mut left: BTreeMap<usize, Decimal> = books.iter().map(|(at, b)| (*at, b.deltas.values().sum())).collect();
    for spread in spreads {
        let Some(count) = spreads_formed(spread, &left) else { continue };
        for leg in &spread.legs {
            let taken = count * leg.ratio;
            if let (Some(delta), Some(book)) = (left.get_mut(&leg.commodity), books.get_mut(&leg.commodity)) {
                *delta -= if delta.is_sign_positive() { taken } else { -taken };
                book.commodity_credit += taken * book.price_risk_per_delta() * spread.credit;
            }
        }
    }
}

/// How many of `spread` the deltas allow. `None` when a leg is missing or stands on the wrong side.
fn spreads_formed(spread: &CommoditySpread, deltas: &BTreeMap<usize, Decimal>) -> Option<Decimal> {
    let mut count: Option<Decimal> = None;
    let mut side_a_is_bought = None;
    for leg in &spread.legs {
        let delta = deltas.get(&leg.commodity).filter(|d| !d.is_zero())?;
        let bought = delta.is_sign_positive();
        let a_is_bought = bought == (leg.side == LegSide::A);
        if *side_a_is_bought.get_or_insert(a_is_bought) != a_is_bought {
            return None;
        }
        let possible = delta.abs() / leg.ratio;
        count = Some(count.map_or(possible, |c| c.min(possible)));
    }
    count
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::Side;
    use rust_decimal::dec;

    use super::*;

    const JAN: Date = date(2027, 1, 28);
    const FEB: Date = date(2027, 2, 25);

    /// Price moves of a unit in the order of the 16 scenarios: none, then a third, two thirds and the whole of the range
    /// up and down, each twice for the two volatility moves, then two extreme moves of which a part counts.
    fn future(commodity: usize, month: Date, range: Decimal) -> ContractRisk {
        let third = range / dec!(3);
        let moves = [dec!(0), third, -third, third * dec!(2), -third * dec!(2), range, -range];
        let mut losses = [Decimal::ZERO; SCENARIOS];
        for (at, up) in moves.into_iter().enumerate() {
            losses[at * 2] = -up;
            losses[at * 2 + 1] = -up;
        }
        losses[14] = -range * dec!(0.7);
        losses[15] = range * dec!(0.7);
        ContractRisk {
            commodity,
            option: None,
            month,
            value: dec!(1000),
            underlying_value: Some(dec!(1000)),
            losses,
            delta: Decimal::ONE,
            factor: Decimal::ONE,
        }
    }

    /// Loses `most` when bought and the price falls, and gains `most` when it rises.
    fn call(value: Decimal, most: Decimal, delta: Decimal) -> ContractRisk {
        let mut losses = [Decimal::ZERO; SCENARIOS];
        losses[10] = -most;
        losses[12] = most;
        ContractRisk { option: Some(Side::Call), value, losses, delta, ..future(0, JAN, dec!(0)) }
    }

    fn commodity(spreads: Vec<MonthSpread>) -> Commodity {
        Commodity { code: "ALPHA".into(), spreads, short_option_minimum: Decimal::ZERO }
    }

    fn jan_feb(charge: Decimal) -> MonthSpread {
        let leg = |month, side| SpreadLeg { from: month, to: month, side, ratio: Decimal::ONE };
        MonthSpread { legs: [leg(JAN, LegSide::A), leg(FEB, LegSide::B)], charge }
    }

    fn one(commodities: &[Commodity], positions: &[(&ContractRisk, i64)]) -> Span {
        let positions: Vec<Position<'_>> =
            positions.iter().map(|(risk, units)| Position { risk, units: Decimal::from(*units) }).collect();
        let mut out = span(commodities, &[], &positions);
        assert_eq!(out.len(), 1);
        out.remove(0)
    }

    use crate::domain::risk_file::SpreadLeg;

    #[test]
    fn r1_a_future_needs_its_largest_loss_whichever_way_it_was_traded() {
        let risk = future(0, JAN, dec!(90));
        let bought = one(&[commodity(vec![])], &[(&risk, 50)]);
        assert_eq!((bought.margin, bought.worst_scenario), (dec!(4500), Some(13)));
        let sold = one(&[commodity(vec![])], &[(&risk, -50)]);
        assert_eq!((sold.margin, sold.worst_scenario), (dec!(4500), Some(11)));
    }

    #[test]
    fn r1_opposite_expiries_offset_and_pay_the_spread_charge() {
        let (jan, feb) = (future(0, JAN, dec!(90)), future(0, FEB, dec!(90)));
        let span = one(&[commodity(vec![jan_feb(dec!(18))])], &[(&jan, 50), (&feb, -50)]);
        assert_eq!((span.scan_risk, span.month_spread_charge, span.margin), (dec!(0), dec!(900), dec!(900)));
        // 20 more in January: 20 stay without a partner and pay the full risk
        let span = one(&[commodity(vec![jan_feb(dec!(18))])], &[(&jan, 70), (&feb, -50)]);
        assert_eq!((span.scan_risk, span.month_spread_charge), (dec!(1800), dec!(900)));
        // both bought: no offset, so no charge
        let span = one(&[commodity(vec![jan_feb(dec!(18))])], &[(&jan, 50), (&feb, 50)]);
        assert_eq!((span.scan_risk, span.month_spread_charge), (dec!(9000), dec!(0)));
    }

    #[test]
    fn r1_spreads_are_formed_in_the_order_of_the_file_and_use_a_delta_once() {
        let mar = date(2027, 3, 25);
        let leg = |month, side| SpreadLeg { from: month, to: month, side, ratio: Decimal::ONE };
        let jan_mar = MonthSpread { legs: [leg(JAN, LegSide::A), leg(mar, LegSide::B)], charge: dec!(30) };
        let rules = commodity(vec![jan_feb(dec!(18)), jan_mar]);
        let risks = [JAN, FEB, mar].map(|m| future(0, m, dec!(90)));
        let span = one(&[rules], &[(&risks[0], 60), (&risks[1], -50), (&risks[2], -50)]);
        assert_eq!(span.month_spread_charge, dec!(50) * dec!(18) + dec!(10) * dec!(30));
    }

    #[test]
    fn r1_a_leg_can_cover_several_expiries_and_take_the_same_side() {
        let leg = |side| SpreadLeg { from: JAN, to: FEB, side, ratio: Decimal::ONE };
        let (jan, feb) = (future(0, JAN, dec!(90)), future(0, FEB, dec!(90)));
        let within = MonthSpread { legs: [leg(LegSide::A), leg(LegSide::B)], charge: dec!(10) };
        let span = one(&[commodity(vec![within])], &[(&jan, 50), (&feb, -30)]);
        assert_eq!(span.month_spread_charge, dec!(300));
        let mut same = jan_feb(dec!(5));
        same.legs[1].side = LegSide::A;
        let span = one(&[commodity(vec![same])], &[(&jan, -50), (&feb, -30)]);
        assert_eq!(span.month_spread_charge, dec!(150));
    }

    #[test]
    fn r1_a_sold_option_needs_its_risk_and_what_buying_it_back_costs() {
        let call = call(dec!(120), dec!(70), dec!(0.5));
        let span = one(&[commodity(vec![])], &[(&call, -10)]);
        assert_eq!((span.scan_risk, span.net_option_value, span.margin), (dec!(700), dec!(-1200), dec!(1900)));
    }

    #[test]
    fn r1_a_sold_option_never_needs_less_than_the_minimum() {
        let far = call(dec!(1), dec!(2), dec!(0.01));
        let rules = Commodity { short_option_minimum: dec!(5), ..commodity(vec![]) };
        let span = one(&[rules], &[(&far, -10)]);
        assert_eq!((span.scan_risk, span.short_option_minimum, span.margin), (dec!(20), dec!(50), dec!(60)));
    }

    #[test]
    fn r2_bought_options_alone_need_no_span_margin() {
        // the file may show a larger loss than the option is worth: nobody can lose that
        let nearly_worthless = call(dec!(3), dec!(8), dec!(0.1));
        assert_eq!(one(&[commodity(vec![])], &[(&nearly_worthless, 10)]).margin, dec!(0));
        let worth_more = call(dec!(120), dec!(70), dec!(0.5));
        assert_eq!(one(&[commodity(vec![])], &[(&worth_more, 10)]).margin, dec!(-500));
        // with a sold future beside it the cap is gone
        let future = future(0, JAN, dec!(0));
        assert_eq!(one(&[commodity(vec![])], &[(&nearly_worthless, 10), (&future, -1)]).margin, dec!(50));
    }

    #[test]
    fn values_of_options_count_in_rupees_for_the_whole_unit() {
        let currency = ContractRisk { factor: dec!(1000), ..call(dec!(0.25), dec!(200), dec!(0.5)) };
        assert_eq!(one(&[commodity(vec![])], &[(&currency, -4)]).net_option_value, dec!(-1000));
    }

    #[test]
    fn r1_commodities_that_move_together_get_a_part_of_their_price_risk_back() {
        let (big, small) = (future(0, JAN, dec!(90)), future(1, JAN, dec!(30)));
        let leg = |commodity, side, ratio| CommodityLeg { commodity, side, ratio };
        let spread = CommoditySpread {
            legs: vec![leg(0, LegSide::A, dec!(1)), leg(1, LegSide::B, dec!(3))],
            credit: dec!(0.75),
        };
        let rules = [commodity(vec![]), commodity(vec![])];
        let of = |a: i64, b: i64| {
            let positions = [(&big, a), (&small, b)].map(|(risk, n)| Position { risk, units: Decimal::from(n) });
            span(&rules, std::slice::from_ref(&spread), &positions)
        };
        // 10 bought against 60 sold: 10 spreads take all of the first and half of the second
        let out = of(10, -60);
        assert_eq!((out[0].commodity_credit, out[1].commodity_credit), (dec!(675), dec!(675)));
        assert_eq!((out[0].margin, out[1].margin), (dec!(225), dec!(1125)));
        assert!(of(10, 60).iter().all(|s| s.commodity_credit.is_zero()), "both bought: nothing offsets");
        assert!(of(10, 0).iter().all(|s| s.commodity_credit.is_zero()));
    }

    use crate::domain::risk_file::CommodityLeg;
}
