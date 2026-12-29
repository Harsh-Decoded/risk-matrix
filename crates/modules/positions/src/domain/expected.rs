//! What a day should open with by our own count: what was held at the close, less what ended, plus what was delivered.

use std::collections::BTreeMap;

use jiff::civil::Date;
use kernel::Segment;
use reference::Identity;
use rust_decimal::Decimal;

use crate::domain::ending::{Becomes, EndOfDay, Endings, Settlement};
use crate::domain::matching::{LeftOut, Opened};
use crate::domain::opening::{Booked, OpeningLine};

/// As many as the database keeps.
const DECIMALS: u32 = 6;

/// One contract of one client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedLine {
    pub client: String,
    pub segment: Segment,
    pub contract: i64,
    /// Below zero when sold, and zero for one that only has a gain of this month.
    pub quantity: i64,
    /// What was paid since the start of the month less what was received, in the currency of the contract.
    pub cost: Decimal,
    /// At the closing price. `None` when nobody knows that.
    pub value: Option<Decimal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expected {
    /// By client and contract.
    pub lines: Vec<ExpectedLine>,
    pub booked: Vec<Booked>,
    /// Positions of which nobody can say what became of them.
    pub unknown: Vec<LeftOut>,
}

/// `booked` is what the day before had booked already, and `next` the next trading day of each segment.
pub fn expect(day: &EndOfDay, booked: Vec<Booked>, next: impl Fn(Segment) -> Date) -> Expected {
    let endings = Endings::new(day);
    let settlements = endings.settlements(&next);
    let settled: BTreeMap<(&str, i64), &Settlement> =
        settlements.iter().map(|s| ((s.client.as_str(), s.contract), s)).collect();
    let mut held: BTreeMap<(String, i64), (Segment, i64, Decimal)> = BTreeMap::new();
    let mut gains: BTreeMap<(String, String), (Option<Segment>, Decimal)> = BTreeMap::new();
    for b in booked {
        gains.entry((b.client, b.contract)).or_insert((b.segment, Decimal::ZERO)).1 += b.amount;
    }
    let mut out = Expected::default();
    for (segment, position) in &day.positions {
        let contract = endings.contract(position.contract);
        let name = || contract.map_or_else(|| "a contract that is not listed".into(), |(_, c)| c.identity.to_string());
        let has_ended = contract.and_then(|(_, c)| c.identity.expiry()).is_some_and(|e| e < next(*segment));
        if !has_ended {
            let line = held.entry((position.client.clone(), position.contract)).or_insert((*segment, 0, Decimal::ZERO));
            (line.1, line.2) = (line.1 + position.quantity, line.2 + position.paid);
            continue;
        }
        let month = position.gains.map(|g| g.month);
        let gain = match settled.get(&(position.client.as_str(), position.contract)).map(|s| &s.becomes) {
            Some(Becomes::Delivery { contract: into, quantity, price }) => {
                let (at, terms) = endings.contract(*into).map(|(s, c)| (s, &c.terms)).expect("it was found there");
                let line = held.entry((position.client.clone(), *into)).or_insert((at, 0, Decimal::ZERO));
                let cost = Decimal::from(*quantity) * terms.multiplier * price;
                (line.1, line.2) = (line.1 + quantity, line.2 + cost);
                // what an option was worth lies in the price of the delivery, and would count twice
                let is_option = contract.is_some_and(|(_, c)| matches!(c.identity, Identity::Option { .. }));
                if is_option { Ok(-position.paid) } else { month.ok_or("its final price is not known") }
            }
            Some(Becomes::Unknown(why)) => Err(*why),
            Some(Becomes::Cash(_) | Becomes::Nothing) | None => month.ok_or("its result is not known"),
        };
        match gain {
            Ok(gain) => {
                gains.entry((position.client.clone(), name())).or_insert((Some(*segment), Decimal::ZERO)).1 += gain;
            }
            Err(why) => out.unknown.push(LeftOut {
                line: out.unknown.len() as u64 + 1,
                client: position.client.clone(),
                contract: name(),
                reason: format!("it has ended, and {why}"),
            }),
        }
    }
    let line = |((client, contract), (segment, quantity, cost)): ((String, i64), (Segment, i64, Decimal))| {
        let value = endings.contract(contract).and_then(|(_, c)| {
            let price = if quantity == 0 { Decimal::ZERO } else { endings.end_price(c)? };
            Some(Decimal::from(quantity) * c.terms.multiplier * price)
        });
        ExpectedLine { client, segment, contract, quantity, cost: cost.round_dp(DECIMALS), value }
    };
    out.lines = held.into_iter().map(line).collect();
    let gain = |((client, contract), (segment, amount)): ((String, String), (_, Decimal))| Booked {
        client,
        segment,
        contract,
        amount: amount.round_dp(DECIMALS),
    };
    out.booked = gains.into_iter().map(gain).filter(|b| !b.amount.is_zero()).collect();
    out
}

impl Expected {
    /// In the form of the broker's file, for a day that has none. `is_listed` says what trades on the day.
    pub fn into_opening(self, is_listed: impl Fn(i64) -> bool, name: impl Fn(i64) -> String) -> Opened {
        let mut left_out = self.unknown;
        let mut lines = Vec::new();
        for line in self.lines.into_iter().filter(|l| l.quantity != 0 || !l.cost.is_zero()) {
            let ExpectedLine { client, contract, quantity, cost, .. } = line;
            if is_listed(contract) {
                lines.push(OpeningLine { client, contract, quantity, cost });
                continue;
            }
            let (line, reason) = (left_out.len() as u64 + 1, "it is not listed on this day".to_string());
            left_out.push(LeftOut { line, client, contract: name(contract), reason });
        }
        Opened { lines, booked: self.booked, left_out, taken_as: vec![] }
    }
}

#[cfg(test)]
pub mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::domain::ending::tests::*;

    /// What the next day should open with after `C1` held these, each with a quantity and what was paid for it.
    pub fn expected(held_at_the_end: &[(i64, i64, Decimal)]) -> (EndOfDay, Expected) {
        let mut day = end_of_day(vec![]);
        let position = |(contract, quantity, paid): &(i64, i64, Decimal)| held(&day, *contract, *quantity, *paid);
        day.positions = held_at_the_end.iter().map(position).collect();
        let expected = expect(&day, vec![], |_| NEXT);
        (day, expected)
    }

    fn lines(expected: &Expected) -> Vec<(i64, i64, Decimal)> {
        expected.lines.iter().map(|l| (l.contract, l.quantity, l.cost)).collect()
    }

    fn booked(expected: &Expected) -> Vec<(&str, Decimal)> {
        expected.booked.iter().map(|b| (b.contract.as_str(), b.amount)).collect()
    }

    #[test]
    fn r15_what_did_not_end_is_carried_over_at_its_cost() {
        let (_, expected) = expected(&[(LATER_FUTURE, 5, dec!(500)), (SHARE, 0, dec!(-40))]);
        assert_eq!(lines(&expected), [(LATER_FUTURE, 5, dec!(500)), (SHARE, 0, dec!(-40))]);
        assert_eq!(expected.lines[0].value, Some(dec!(560)));
        assert_eq!(expected.booked, []);
    }

    #[test]
    fn r15_what_ended_goes_and_its_gain_stays_with_the_month() {
        let before = Booked { client: "C1".into(), segment: None, contract: "OLD".into(), amount: dec!(3) };
        let mut day = end_of_day(vec![]);
        day.positions = vec![held(&day, INDEX_FUTURE, 2, dec!(480)), held(&day, INDEX_CALL, 5, dec!(35))];
        let expected = expect(&day, vec![before], |_| NEXT);
        assert_eq!(lines(&expected), []);
        assert_eq!(
            booked(&expected),
            [("INDEX 29 Dec 2026 300 call", dec!(-35)), ("INDEX 29 Dec 2026 future", dec!(20)), ("OLD", dec!(3)),]
        );
    }

    #[test]
    fn r15_delivered_shares_join_those_that_were_held() {
        let (_, expected) = expected(&[(SHARE, 10, dec!(1000)), (SHARE_FUTURE, 5, dec!(530))]);
        assert_eq!(lines(&expected), [(SHARE, 15, dec!(1550))], "five more at 110");
        assert_eq!(booked(&expected), [("ACME 29 Dec 2026 future", dec!(20))]);
    }

    #[test]
    fn r20_the_worth_of_a_delivered_option_counts_once() {
        // bought for 8 each, worth 10 in the end, and the share is at 110
        let (_, expected) = expected(&[(SHARE_CALL, 5, dec!(40))]);
        assert_eq!(lines(&expected), [(SHARE, 5, dec!(500))]);
        assert_eq!(booked(&expected), [("ACME 29 Dec 2026 100 call", dec!(-40))]);
        let of_shares = expected.lines[0].value.unwrap() - expected.lines[0].cost;
        assert_eq!(of_shares + expected.booked[0].amount, dec!(10), "five times 110 less 100 less 8");
    }

    #[test]
    fn r21_the_future_of_a_gold_option_costs_the_strike() {
        let (_, expected) = expected(&[(GOLD_CALL, -2, dec!(-6000))]);
        assert_eq!(lines(&expected), [(GOLD, -2, dec!(-180000))], "two lots of a hundred at 900");
        assert_eq!(booked(&expected), [("GOLD 29 Dec 2026 900 call", dec!(6000))]);
    }

    #[test]
    fn a_position_that_ended_without_a_price_is_named() {
        let mut day = end_of_day(vec![]);
        day.closings.remove(&INDEX_FUTURE);
        day.positions = vec![held(&day, INDEX_FUTURE, 2, dec!(480))];
        let expected = expect(&day, vec![], |_| NEXT);
        assert_eq!((expected.lines.len(), expected.booked.len()), (0, 0));
        assert_eq!(expected.unknown[0].contract, "INDEX 29 Dec 2026 future");
        assert_eq!(expected.unknown[0].reason, "it has ended, and its final price is not known");
    }

    #[test]
    fn r18_a_position_that_the_new_day_does_not_list_is_named_and_not_lost() {
        let (_, expected) = expected(&[(LATER_FUTURE, 5, dec!(500)), (SHARE, 3, dec!(300))]);
        let opened = expected.into_opening(|contract| contract == SHARE, |_| "ACME 28 Jan 2027 future".into());
        assert_eq!(opened.lines.iter().map(|l| l.contract).collect::<Vec<_>>(), [SHARE]);
        assert_eq!(opened.left_out[0].contract, "ACME 28 Jan 2027 future");
        assert_eq!((opened.left_out[0].line, opened.left_out[0].client.as_str()), (1, "C1"));
    }
}
