//! The ban period, as the clearing corporation judges it. Nobody may add to a position in a stock while it is banned.
//! A position is counted in futures: every contract at its delta. The base and the position are counted with the same
//! deltas, so a move of the price is no violation.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rust_decimal::{Decimal, dec};

use crate::domain::holders::Holders;

/// Quantities by contract, below zero when sold.
pub type Held = BTreeMap<i64, i64>;

/// What each client holds in one stock.
pub type ByClient = BTreeMap<Arc<str>, Held>;

/// How many shares one share of a contract acts like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delta {
    pub of_one: Decimal,
    /// We calculated it, because the exchange has none for the contract.
    pub is_ours: bool,
}

impl Delta {
    pub const FUTURE: Self = Self { of_one: Decimal::ONE, is_ours: false };
}

/// A position against its base, both in futures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Judgement {
    pub base: Decimal,
    pub now: Decimal,
    /// What is held beyond the base, or everything when it changed from bought to sold or back. Zero is no violation.
    pub over: Decimal,
    /// Contracts that count with our delta.
    pub estimated: usize,
    /// Contracts that are left out, because nobody has a delta for them.
    pub unknown: usize,
}

impl Judgement {
    pub fn changed_side(&self) -> bool {
        self.base * self.now < Decimal::ZERO
    }

    pub fn is_violation(&self) -> bool {
        self.over > Decimal::ZERO
    }
}

pub fn judge(base: &Held, now: &Held, delta: impl Fn(i64) -> Option<Delta>) -> Judgement {
    let mut out = Judgement::default();
    let contracts: BTreeSet<i64> = base.keys().chain(now.keys()).copied().collect();
    for contract in contracts {
        let of = |held: &Held| Decimal::from(held.get(&contract).copied().unwrap_or_default());
        let Some(delta) = delta(contract) else {
            out.unknown += 1;
            continue;
        };
        out.estimated += usize::from(delta.is_ours);
        out.base += of(base) * delta.of_one;
        out.now += of(now) * delta.of_one;
    }
    out.over = if out.changed_side() { out.now.abs() } else { (out.now.abs() - out.base.abs()).max(Decimal::ZERO) };
    out
}

/// What the clearing corporation is likely to charge for a violation of this value.
pub fn penalty(value: Decimal) -> Decimal {
    (value / Decimal::ONE_HUNDRED).clamp(dec!(5000), dec!(100000)).round_dp(2)
}

/// Adds up what counts as one.
pub fn together(clients: &ByClient, holders: &Holders) -> BTreeMap<Arc<str>, Held> {
    let mut out: BTreeMap<Arc<str>, Held> = BTreeMap::new();
    for (client, held) in clients {
        let sum = out.entry(Arc::clone(holders.of(client))).or_default();
        for (contract, quantity) in held {
            *sum.entry(*contract).or_default() += quantity;
        }
    }
    out
}

/// A day of the ban that is over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JudgedDay {
    pub results: BTreeMap<Arc<str>, Judgement>,
    /// What may be held on the next day.
    pub next_base: ByClient,
}

/// Judges what was held at the end of a day. A day that kept to the base makes its end the new base. After a violation,
/// or when a delta is missing, the base stays. A contract that `has_ended` is gone from the closing positions by itself:
/// that is no violation, and neither is it one to have moved into a later contract before.
pub fn judge_day(
    base: &ByClient,
    closing: &ByClient,
    holders: &Holders,
    delta: impl Fn(i64) -> Option<Delta>,
    has_ended: impl Fn(i64) -> bool,
) -> JudgedDay {
    let what_goes_on =
        |held: &Held| -> Held { held.iter().filter(|(c, _)| !has_ended(**c)).map(|(c, q)| (*c, *q)).collect() };
    let (bases, closings) = (together(base, holders), together(closing, holders));
    let nothing = Held::new();
    let mut out = JudgedDay::default();
    for who in bases.keys().chain(closings.keys()).collect::<BTreeSet<_>>() {
        let of = |all: &BTreeMap<Arc<str>, Held>| all.get(who).cloned().unwrap_or_default();
        let (base, closing) = (of(&bases), of(&closings));
        let without = what_goes_on(&base);
        let results = [judge(&base, &closing, &delta), judge(&without, &closing, &delta)];
        // the first of the two when they are the same
        let kindest = results.into_iter().min_by_key(|r| r.over).expect("there are two");
        out.results.insert(Arc::clone(who), kindest);
    }
    for client in base.keys().chain(closing.keys()).collect::<BTreeSet<_>>() {
        let result = &out.results[holders.of(client)];
        let stays = result.is_violation() || result.unknown > 0;
        let next = what_goes_on(if stays { base } else { closing }.get(client).unwrap_or(&nothing));
        if !next.is_empty() {
            out.next_base.insert(Arc::clone(client), next);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use reference::{Client, ClientStatus, Snapshot};

    use super::*;

    const FUTURE: i64 = 1;
    const CALL: i64 = 2;
    const PUT: i64 = 3;

    fn held(of: &[(i64, i64)]) -> Held {
        of.iter().copied().collect()
    }

    fn deltas(contract: i64) -> Option<Delta> {
        let of_one = match contract {
            FUTURE => dec!(1),
            CALL => dec!(0.5),
            PUT => dec!(-0.4),
            _ => return None,
        };
        Some(Delta { of_one, is_ours: false })
    }

    fn over(base: &[(i64, i64)], now: &[(i64, i64)]) -> Decimal {
        judge(&held(base), &held(now), deltas).over
    }

    #[test]
    fn r17_contracts_count_at_their_deltas() {
        let j = judge(&held(&[(FUTURE, 1000)]), &held(&[(CALL, 1000), (PUT, -1000)]), deltas);
        assert_eq!((j.base, j.now, j.over), (dec!(1000), dec!(900), dec!(0)));
    }

    #[test]
    fn r18_what_goes_beyond_the_base_is_a_violation_and_after_a_change_of_side_all_of_it() {
        assert_eq!(over(&[(FUTURE, 1000)], &[(FUTURE, 1000), (CALL, 500)]), dec!(250));
        assert_eq!(over(&[(FUTURE, -1000)], &[(FUTURE, -1500)]), dec!(500));
        assert_eq!(over(&[(FUTURE, 1000)], &[(FUTURE, 400)]), dec!(0));
        assert_eq!(over(&[(FUTURE, 1000)], &[(FUTURE, -100)]), dec!(100));
        assert_eq!(over(&[], &[(FUTURE, 100)]), dec!(100));
        assert_eq!(over(&[(FUTURE, 1000)], &[]), dec!(0));
    }

    #[test]
    fn r19_other_deltas_alone_are_no_violation() {
        let position = held(&[(CALL, 1000)]);
        for of_one in [dec!(0.1), dec!(0.9)] {
            let j = judge(&position, &position, |_| Some(Delta { of_one, is_ours: false }));
            assert_eq!((j.base, j.over), (dec!(1000) * of_one, dec!(0)));
        }
    }

    fn clients(of: &[(&str, &[(i64, i64)])]) -> ByClient {
        of.iter().map(|(client, h)| (Arc::from(*client), held(h))).collect()
    }

    #[test]
    fn r20_a_reduced_position_is_the_new_base_and_a_violation_is_not() {
        let base = clients(&[("A", &[(FUTURE, 1000)]), ("B", &[(FUTURE, 1000)]), ("C", &[(FUTURE, 1000)])]);
        let closing = clients(&[("A", &[(FUTURE, 600)]), ("B", &[(FUTURE, 1200)]), ("D", &[(CALL, 100)])]);
        let day = judge_day(&base, &closing, &Holders::default(), deltas, |_| false);
        let results: Vec<_> = day.results.iter().map(|(who, j)| (&**who, j.over)).collect();
        assert_eq!(results, [("A", dec!(0)), ("B", dec!(200)), ("C", dec!(0)), ("D", dec!(50))]);
        // C closed everything, and D had nothing to begin with
        assert_eq!(day.next_base, clients(&[("A", &[(FUTURE, 600)]), ("B", &[(FUTURE, 1000)])]));
    }

    #[test]
    fn r17_a_broker_account_may_move_a_position_between_its_clients() {
        let client = |code: &str| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: Some("B1".into()),
            trade_ids: vec![],
        };
        let holders = Holders::new(&Snapshot { clients: vec![client("C1"), client("C2")], ..Snapshot::default() });
        let base = clients(&[("C1", &[(FUTURE, 1000)])]);
        let closing = clients(&[("C1", &[(FUTURE, 300)]), ("C2", &[(FUTURE, 600)])]);
        let day = judge_day(&base, &closing, &holders, deltas, |_| false);
        assert_eq!(day.results.len(), 1);
        assert_eq!((day.results["B1"].now, day.results["B1"].over), (dec!(900), dec!(0)));
        assert_eq!(day.next_base, closing);
    }

    #[test]
    fn e5_without_a_delta_nobody_can_say_that_a_position_was_reduced() {
        let (base, closing) = (clients(&[("A", &[(FUTURE, 1000)])]), clients(&[("A", &[(FUTURE, 500), (9, 100)])]));
        let day = judge_day(&base, &closing, &Holders::default(), deltas, |_| false);
        assert_eq!((day.results["A"].unknown, &day.next_base), (1, &base));
        let ours = |_| Some(Delta { of_one: dec!(0.5), is_ours: true });
        assert_eq!(judge(&base[&Arc::from("A")], &closing[&Arc::from("A")], ours).estimated, 2);
    }

    #[test]
    fn r18_a_contract_that_ends_makes_no_violation_and_can_be_rolled_over() {
        // the put stands for a future of the next month
        let later = |contract| if contract == PUT { Some(Delta::FUTURE) } else { deltas(contract) };
        let base = clients(&[("A", &[(FUTURE, 1000), (PUT, -400)]), ("B", &[(FUTURE, 1000), (PUT, 400)])]);
        let closing = clients(&[("A", &[(PUT, -400)]), ("B", &[(PUT, 1400)])]);
        let day = judge_day(&base, &closing, &Holders::default(), later, |c| c == FUTURE);
        assert_eq!([day.results["A"].over, day.results["B"].over], [dec!(0); 2]);
        assert_eq!(day.next_base, closing);
        let more = clients(&[("B", &[(PUT, 1500)])]);
        let day = judge_day(&base, &more, &Holders::default(), later, |c| c == FUTURE);
        assert_eq!((day.results["B"].over, &day.next_base["B"]), (dec!(100), &held(&[(PUT, 400)])));
    }

    #[test]
    fn r21_the_penalty_is_one_percent_between_5_000_and_1_lakh() {
        assert_eq!([dec!(100000), dec!(700000), dec!(90000000)].map(penalty), [dec!(5000), dec!(7000), dec!(100000)]);
    }
}
