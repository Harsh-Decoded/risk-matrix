//! What a day should open with by our own count: what was held at the close, less what ended, plus what was delivered,
//! and all of it as company actions left it.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use kernel::Segment;
use reference::{Contract, Identity, Now, Ratio};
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

/// What company actions made of contracts between the end of the day before and the next one.
#[derive(Debug, Default)]
pub struct Actions {
    /// Futures and options, by contract.
    pub contracts: HashMap<i64, Now>,
    /// By segment and underlying, because the last day of two exchanges can differ.
    pub shares: HashMap<(Segment, i64), Ratio>,
}

/// `booked` is what the day before had booked already, and `next` the next trading day of each segment.
pub fn expect(day: &EndOfDay, booked: Vec<Booked>, actions: &Actions, next: impl Fn(Segment) -> Date) -> Expected {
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
        let mut line = ExpectedLine { client, segment, contract, quantity, cost, value };
        if let Some((_, c)) = endings.contract(contract) {
            actions.apply(&mut line, c);
        }
        ExpectedLine { cost: line.cost.round_dp(DECIMALS), ..line }
    };
    out.lines = held.into_iter().map(line).collect();
    out.lines.sort_by(|a, b| (&a.client, a.contract).cmp(&(&b.client, b.contract)));
    let gain = |((client, contract), (segment, amount)): ((String, String), (_, Decimal))| Booked {
        client,
        segment,
        contract,
        amount: amount.round_dp(DECIMALS),
    };
    out.booked = gains.into_iter().map(gain).filter(|b| !b.amount.is_zero()).collect();
    out
}

impl Actions {
    /// The value stays: more shares are worth less each. Only a dividend that the exchange takes off the price of a future
    /// is neither won nor lost, so it leaves what was paid too.
    fn apply(&self, line: &mut ExpectedLine, contract: &Contract) {
        if let Some(ratio) = self.shares.get(&(line.segment, contract.underlying_id)) {
            line.quantity = ratio.quantity(line.quantity);
        } else if let Some(now) = self.contracts.get(&line.contract) {
            let lowered = Decimal::from(line.quantity) * contract.terms.multiplier * now.lowered;
            (line.cost, line.value) = (line.cost - lowered, line.value.map(|v| v - lowered));
            (line.contract, line.quantity) = (now.contract, now.ratio.quantity(line.quantity));
        }
    }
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
        let expected = expect(&day, vec![], &Actions::default(), |_| NEXT);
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
        let expected = expect(&day, vec![before], &Actions::default(), |_| NEXT);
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

    fn after(actions: &Actions, held_at_the_end: &[(i64, i64, Decimal)]) -> Vec<ExpectedLine> {
        let (day, _) = expected(held_at_the_end);
        expect(&day, vec![], actions, |_| NEXT).lines
    }

    #[test]
    fn r22_a_bonus_gives_more_shares_at_the_same_cost() {
        let bonus = Ratio::new(dec!(3), dec!(2)).unwrap();
        let actions = Actions { shares: HashMap::from([((Segment::NseCash, ACME), bonus)]), ..Actions::default() };
        let lines = after(&actions, &[(SHARE, 11, dec!(1000)), (SHARE_ON_BSE, 10, dec!(900))]);
        assert_eq!((lines[0].quantity, lines[0].cost, lines[0].value), (16, dec!(1000), Some(dec!(1210))));
        assert_eq!(
            (lines[1].contract, lines[1].quantity),
            (SHARE_ON_BSE, 10),
            "that exchange has seen the day already"
        );
    }

    #[test]
    fn r22_a_split_moves_a_future_to_its_new_lots() {
        let now = Now { contract: 77, ratio: Ratio::new(dec!(500), dec!(100)).unwrap(), lowered: dec!(0) };
        let actions = Actions { contracts: HashMap::from([(LATER_FUTURE, now)]), ..Actions::default() };
        let lines = after(&actions, &[(LATER_FUTURE, -100, dec!(-11000)), (SHARE, 1, dec!(100))]);
        let found: Vec<_> = lines.iter().map(|l| (l.contract, l.quantity, l.cost, l.value)).collect();
        assert_eq!(found[0], (SHARE, 1, dec!(100), Some(dec!(110))), "the share has no action on the list");
        assert_eq!(found[1], (77, -500, dec!(-11000), Some(dec!(-11200))));
    }

    #[test]
    fn a_dividend_that_the_exchange_takes_off_a_future_is_neither_won_nor_lost() {
        let now = Now { contract: LATER_FUTURE, ratio: Ratio::ONE, lowered: dec!(10) };
        let actions = Actions { contracts: HashMap::from([(LATER_FUTURE, now)]), ..Actions::default() };
        let lines = after(&actions, &[(LATER_FUTURE, 5, dec!(500))]);
        assert_eq!((lines[0].quantity, lines[0].cost, lines[0].value), (5, dec!(450), Some(dec!(510))));
    }

    #[test]
    fn a_position_that_ended_without_a_price_is_named() {
        let mut day = end_of_day(vec![]);
        day.closings.remove(&INDEX_FUTURE);
        day.positions = vec![held(&day, INDEX_FUTURE, 2, dec!(480))];
        let expected = expect(&day, vec![], &Actions::default(), |_| NEXT);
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
