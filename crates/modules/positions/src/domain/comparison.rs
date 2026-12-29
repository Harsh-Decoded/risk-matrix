//! What the broker's opening file says against our own count.

use std::collections::BTreeMap;

use kernel::Segment;
use reference::Owners;
use rust_decimal::Decimal;

use crate::domain::ending::Endings;
use crate::domain::expected::Expected;
use crate::domain::opening::Opening;

/// Both sides round, so a cost may differ by as many rupees.
const TOLERANCE: Decimal = Decimal::ONE;
pub const CASH: [Segment; 2] = [Segment::NseCash, Segment::BseCash];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    /// The broker's file does not have it.
    OnlyOurs,
    /// We do not have it.
    OnlyBroker,
    Quantity,
    /// The same quantity at another cost, so the result of the month differs.
    Cost,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Side {
    pub quantity: i64,
    pub cost: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    pub client: String,
    /// Of a share, one of its contracts: the broker's file does not say on which exchange or in which series it is held.
    pub contract: i64,
    pub ours: Side,
    pub broker: Side,
    pub difference: Difference,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    /// By client and contract.
    pub differences: Vec<Compared>,
    /// Positions that were looked at.
    pub compared: usize,
}

/// A share counts once, whatever the exchange and the series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Share(i64),
    Contract(i64),
}

#[derive(Default)]
struct Both {
    contract: i64,
    ours: Option<Side>,
    broker: Option<Side>,
    /// Of ours at the closing prices, while all of them are known.
    value: Option<Decimal>,
}

/// `segments` are those of which we know the close. Nothing in another one is looked at.
pub fn compare(expected: &Expected, broker: &Opening, endings: &Endings<'_>, segments: &[Segment]) -> Comparison {
    let clients = endings.clients();
    let owners = Owners::new(clients);
    let of = |id: i64| match endings.contract(id) {
        Some((segment, contract)) if CASH.contains(&segment) => (Some(segment), What::Share(contract.underlying_id)),
        Some((segment, _)) => (Some(segment), What::Contract(id)),
        None => (None, What::Contract(id)),
    };
    let mut all: BTreeMap<(String, What), Both> = BTreeMap::new();
    for line in expected.lines.iter().filter(|l| segments.contains(&l.segment)) {
        let both = all.entry((line.client.clone(), of(line.contract).1)).or_default();
        both.value = if both.ours.is_some() { both.value } else { Some(Decimal::ZERO) };
        both.value = both.value.zip(line.value).map(|(sum, more)| sum + more);
        let side = both.ours.get_or_insert_default();
        (side.quantity, side.cost) = (side.quantity + line.quantity, side.cost + line.cost);
        both.contract = line.contract;
    }
    for line in &broker.lines {
        let (segment, what) = of(line.contract);
        if segment.is_some_and(|s| !segments.contains(&s)) {
            continue;
        }
        let owner = owners.of_line(&line.client, segment).map_or(&line.client, |at| &clients[at].code);
        let both = all.entry((owner.clone(), what)).or_default();
        let side = both.broker.get_or_insert_default();
        (side.quantity, side.cost) = (side.quantity + line.quantity, side.cost + line.cost);
        both.contract = line.contract;
    }
    // a new month begins without what was closed in the last one
    all.retain(|_, both| both.broker.is_some() || both.ours.is_some_and(|o| o.quantity != 0));
    let compared = all.len();
    let differences = all.into_iter().filter_map(|((client, _), both)| {
        let (ours, broker) = (both.ours.unwrap_or_default(), both.broker.unwrap_or_default());
        let is_close = |to: Decimal| (broker.cost - to).abs() <= TOLERANCE;
        let value = if both.ours.is_some() { both.value } else { Some(Decimal::ZERO) };
        let difference = match (both.ours, both.broker) {
            (Some(_), None) => Difference::OnlyOurs,
            (None, Some(b)) if b.quantity != 0 => Difference::OnlyBroker,
            _ if ours.quantity != broker.quantity => Difference::Quantity,
            _ if is_close(ours.cost) || value.is_some_and(is_close) => return None,
            _ => Difference::Cost,
        };
        Some(Compared { client, contract: both.contract, ours, broker, difference })
    });
    Comparison { differences: differences.collect(), compared }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::domain::ending::tests::*;
    use crate::domain::expected::tests::expected;
    use crate::domain::opening::OpeningLine;

    /// Differences after `C1` held `ours`, against the lines of the broker's file for the next day.
    fn differences(ours: &[(i64, i64, Decimal)], broker: &[(&str, i64, i64, Decimal)]) -> Vec<(Difference, i64, i64)> {
        in_segments(ours, broker, &Segment::ALL).differences.iter().map(short).collect()
    }

    fn short(c: &Compared) -> (Difference, i64, i64) {
        (c.difference, c.ours.quantity, c.broker.quantity)
    }

    fn in_segments(
        ours: &[(i64, i64, Decimal)],
        broker: &[(&str, i64, i64, Decimal)],
        segments: &[Segment],
    ) -> Comparison {
        let (day, expected) = expected(ours);
        let line = |(client, contract, quantity, cost): &(&str, i64, i64, Decimal)| OpeningLine {
            client: client.to_string(),
            contract: *contract,
            quantity: *quantity,
            cost: *cost,
        };
        let lines = broker.iter().map(line).collect();
        let broker = Opening { day: NEXT, lines, booked: vec![], unrecognised: vec![] };
        compare(&expected, &broker, &Endings::new(&day), segments)
    }

    #[test]
    fn r16_a_quantity_must_be_the_same() {
        let ours = [(LATER_FUTURE, 5, dec!(500))];
        assert_eq!(differences(&ours, &[("C1", LATER_FUTURE, 5, dec!(500))]), []);
        assert_eq!(differences(&ours, &[("C1", LATER_FUTURE, 6, dec!(500))]), [(Difference::Quantity, 5, 6)]);
        assert_eq!(differences(&ours, &[]), [(Difference::OnlyOurs, 5, 0)]);
        assert_eq!(differences(&[], &[("C1", LATER_FUTURE, 6, dec!(500))]), [(Difference::OnlyBroker, 0, 6)]);
        assert_eq!(differences(&ours, &[("C1", LATER_FUTURE, 0, dec!(-3))]), [(Difference::Quantity, 5, 0)]);
    }

    #[test]
    fn r16_a_cost_may_differ_by_a_rupee_or_be_the_value_at_the_closing_price() {
        let ours = [(LATER_FUTURE, 5, dec!(500))];
        let at = |cost| differences(&ours, &[("C1", LATER_FUTURE, 5, cost)]);
        assert_eq!(at(dec!(501)), []);
        assert_eq!(at(dec!(501.01)), [(Difference::Cost, 5, 5)]);
        assert_eq!(at(dec!(560)), [], "five times 112, a new month");
    }

    #[test]
    fn r16_what_was_closed_counts_only_when_the_broker_names_it() {
        let ours = [(LATER_FUTURE, 0, dec!(-40))];
        assert_eq!(differences(&ours, &[]), [], "a new month begins without it");
        assert_eq!(differences(&ours, &[("C1", LATER_FUTURE, 0, dec!(-40))]), []);
        assert_eq!(differences(&ours, &[("C1", LATER_FUTURE, 0, dec!(-90))]), [(Difference::Cost, 0, 0)]);
        let unknown_trades = differences(&[], &[("C1", LATER_FUTURE, 0, dec!(-90))]);
        assert_eq!(unknown_trades, [(Difference::Cost, 0, 0)], "bought and sold on a day, and we know nothing of it");
    }

    #[test]
    fn r16_a_share_is_the_same_on_every_exchange() {
        let ours = [(SHARE, 10, dec!(1000)), (SHARE_ON_BSE, -4, dec!(-420))];
        assert_eq!(differences(&ours, &[("C1", SHARE, 6, dec!(580))]), []);
        assert_eq!(differences(&ours, &[("C1", SHARE, 6, dec!(664))]), [], "ten at 110 less four at 109");
    }

    #[test]
    fn r16_the_broker_may_name_a_client_by_an_id() {
        assert_eq!(differences(&[(SHARE, 1, dec!(100))], &[("T1", SHARE, 1, dec!(100))]), []);
        let other = [(Difference::OnlyOurs, 1, 0), (Difference::OnlyBroker, 0, 1)];
        assert_eq!(differences(&[(SHARE, 1, dec!(100))], &[("C2", SHARE, 1, dec!(100))]), other);
    }

    #[test]
    fn r15_a_delivery_is_part_of_what_we_expect() {
        let ours = [(SHARE_FUTURE, 5, dec!(530))];
        assert_eq!(differences(&ours, &[("C1", SHARE, 5, dec!(550))]), []);
    }

    #[test]
    fn a_segment_that_is_not_closed_is_not_compared() {
        let ours = [(SHARE, 1, dec!(100))];
        let broker = [("C1", SHARE, 1, dec!(100)), ("C1", GOLD, 7, dec!(1))];
        let all = in_segments(&ours, &broker, &[Segment::NseCash, Segment::BseCash]);
        assert_eq!(all, Comparison { differences: vec![], compared: 1 });
        let other = in_segments(&ours, &broker, &[Segment::Mcx]);
        assert_eq!(other.differences.iter().map(short).collect::<Vec<_>>(), [(Difference::OnlyBroker, 0, 7)]);
    }
}
