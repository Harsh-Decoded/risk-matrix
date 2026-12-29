//! What becomes of positions whose contract has ended: money, shares or a future.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::Segment;
use reference::{Client, ClosingPrices, Contract, Identity, Side, Snapshot, UnderlyingKind};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::domain::closing::ClosedPosition;
use crate::domain::price::ended_at;

/// NSE's ordinary series of a share.
const USUAL_SERIES: &str = "EQ";

/// Everything that is known about the end of a day.
#[derive(Debug, Default)]
pub struct EndOfDay {
    pub snapshot: Snapshot,
    /// By contract.
    pub closings: HashMap<i64, ClosingPrices>,
    pub positions: Vec<(Segment, ClosedPosition)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Becomes {
    /// Money, at this final price.
    Cash(Decimal),
    /// The option was not in the money.
    Nothing,
    /// Shares or a future at this price. The quantity is below zero when they are given away.
    Delivery { contract: i64, quantity: i64, price: Decimal },
    /// Nobody can say it, and why.
    Unknown(&'static str),
}

/// One position that ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    pub client: String,
    pub segment: Segment,
    pub contract: i64,
    /// Below zero when sold.
    pub quantity: i64,
    pub becomes: Becomes,
}

/// Finds the contracts of a day by what a settlement needs.
pub struct Endings<'d> {
    day: &'d EndOfDay,
    contracts: HashMap<i64, (Segment, &'d Contract)>,
    /// The contract in which a share is delivered, by underlying.
    shares: HashMap<i64, &'d Contract>,
}

impl<'d> Endings<'d> {
    pub fn new(day: &'d EndOfDay) -> Self {
        let of = |segment| day.snapshot.days.get(&segment).map_or(&[][..], |d| d.contracts());
        let contracts = Segment::ALL.into_iter().flat_map(|s| of(s).iter().map(move |c| (c.id, (s, c)))).collect();
        let mut shares: HashMap<i64, &Contract> = HashMap::new();
        for share in of(Segment::NseCash).iter().chain(of(Segment::BseCash)) {
            let held = shares.entry(share.underlying_id).or_insert(share);
            if share.identity.series() == Some(USUAL_SERIES) {
                *held = share;
            }
        }
        Self { day, contracts, shares }
    }

    pub fn contract(&self, id: i64) -> Option<(Segment, &'d Contract)> {
        self.contracts.get(&id).copied()
    }

    pub fn clients(&self) -> &'d [Client] {
        &self.day.snapshot.clients
    }

    /// What the contract was worth at the end of the day.
    pub fn end_price(&self, contract: &Contract) -> Option<Decimal> {
        ended_at(&contract.identity, self.day.closings.get(&contract.id)?).map(|p| p.price)
    }

    /// Every position in a contract that has ended before `next`, the next trading day of its segment.
    pub fn settlements(&self, next: impl Fn(Segment) -> Date) -> Vec<Settlement> {
        let ended = |(segment, position): &(Segment, ClosedPosition)| {
            let (_, contract) = self.contract(position.contract)?;
            let has_ended = contract.identity.expiry()? < next(*segment);
            (has_ended && position.quantity != 0).then(|| Settlement {
                client: position.client.clone(),
                segment: *segment,
                contract: contract.id,
                quantity: position.quantity,
                becomes: self.becomes(contract, position),
            })
        };
        self.day.positions.iter().filter_map(ended).collect()
    }

    fn becomes(&self, contract: &Contract, position: &ClosedPosition) -> Becomes {
        let kind = self.day.snapshot.underlyings.get(&contract.underlying_id).map(|u| u.kind);
        match (kind, &contract.identity) {
            (Some(UnderlyingKind::Share), Identity::Future { .. }) => {
                let share = self.shares.get(&contract.underlying_id).copied();
                match position.price {
                    Some(price) => delivery(contract, share, position.quantity, price),
                    None => Becomes::Unknown("its final price is not known"),
                }
            }
            (Some(UnderlyingKind::Share), Identity::Option { strike, side, .. }) => {
                let share = self.shares.get(&contract.underlying_id).copied();
                let price = self.price_of_underlying(contract, share);
                option(contract, (*strike, *side), share, price, position.quantity)
            }
            (Some(UnderlyingKind::Commodity), Identity::Option { strike, side, .. }) => {
                let future = self.future_of(contract);
                let price = future.and_then(|f| self.end_price(f)).or_else(|| self.price_of_underlying(contract, None));
                option(contract, (*strike, *side), future, price, position.quantity)
            }
            (Some(_), _) => match position.price {
                Some(price) if price.is_zero() => Becomes::Nothing,
                Some(price) => Becomes::Cash(price),
                None => Becomes::Unknown("its final price is not known"),
            },
            (None, _) => Becomes::Unknown("nobody knows what it was written on"),
        }
    }

    /// The exchange's file gives it with the option.
    fn price_of_underlying(&self, option: &Contract, share: Option<&Contract>) -> Option<Decimal> {
        let given = self.day.closings.get(&option.id).and_then(|c| c.underlying);
        given.or_else(|| self.end_price(share?))
    }

    /// The future that a commodity option turns into: the first one that ends after it.
    fn future_of(&self, option: &Contract) -> Option<&'d Contract> {
        let ends = option.identity.expiry()?;
        let all = self.day.snapshot.days.get(&Segment::Mcx)?.contracts().iter();
        all.filter(|c| c.underlying_id == option.underlying_id && matches!(c.identity, Identity::Future { .. }))
            .filter(|c| c.identity.expiry().is_some_and(|e| e > ends))
            .min_by_key(|c| c.identity.expiry())
    }
}

fn option(
    contract: &Contract,
    (strike, side): (Decimal, Side),
    into: Option<&Contract>,
    price: Option<Decimal>,
    quantity: i64,
) -> Becomes {
    let Some(price) = price else { return Becomes::Unknown("the final price of what it was written on is not known") };
    match side {
        Side::Call if price > strike => delivery(contract, into, quantity, strike),
        Side::Put if price < strike => delivery(contract, into, -quantity, strike),
        _ => Becomes::Nothing,
    }
}

fn delivery(from: &Contract, into: Option<&Contract>, quantity: i64, price: Decimal) -> Becomes {
    let Some(into) = into else { return Becomes::Unknown("what it was written on is not listed") };
    let quantity = Decimal::from(quantity) * from.terms.multiplier / into.terms.multiplier;
    match quantity.to_i64().filter(|whole| Decimal::from(*whole) == quantity) {
        Some(quantity) => Becomes::Delivery { contract: into.id, quantity, price },
        None => Becomes::Unknown("its quantity does not fit what it was written on"),
    }
}

#[cfg(test)]
pub mod tests {
    use jiff::civil::date;
    use reference::{ClientStatus, DayState, SegmentDay, Terms, TradeId, Underlying};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::closing::Gains;

    pub const DAY: Date = date(2026, 12, 29);
    pub const NEXT: Date = date(2026, 12, 30);
    const LATER: Date = date(2027, 1, 28);

    pub const INDEX_FUTURE: i64 = 1;
    pub const INDEX_CALL: i64 = 2;
    pub const SHARE_FUTURE: i64 = 3;
    pub const SHARE_CALL: i64 = 4;
    pub const SHARE_PUT: i64 = 5;
    pub const LATER_FUTURE: i64 = 6;
    pub const SHARE: i64 = 11;
    pub const SHARE_ON_BSE: i64 = 12;
    pub const GOLD_CALL: i64 = 21;
    pub const GOLD_PUT: i64 = 22;
    pub const GOLD: i64 = 23;
    const LATER_GOLD: i64 = 24;
    pub const DOLLAR: i64 = 31;

    const INDEX: i64 = 100;
    pub const ACME: i64 = 101;
    const METAL: i64 = 102;
    const PAIR: i64 = 103;

    fn contract(id: i64, underlying_id: i64, identity: Identity, multiplier: Decimal) -> Contract {
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id, closing: None }
    }

    /// The end of a day on which contracts on an index at 250, a share at 110 and a dollar ended. Of the options on gold,
    /// whose future ended at 1000, the strikes are 900. Client `C1` trades under `T1` too.
    pub fn end_of_day(positions: Vec<(Segment, ClosedPosition)>) -> EndOfDay {
        let future = |id, on, symbol: &str, expiry, multiplier| {
            contract(id, on, Identity::Future { symbol: symbol.into(), expiry }, multiplier)
        };
        let option = |id, on, symbol: &str, strike, side, multiplier| {
            contract(id, on, Identity::Option { symbol: symbol.into(), expiry: DAY, strike, side }, multiplier)
        };
        let share = |id, series: Option<&str>| {
            let identity = Identity::Cash { symbol: "ACME".into(), series: series.map(String::from) };
            contract(id, ACME, identity, Decimal::ONE)
        };
        let one = Decimal::ONE;
        let segments = [
            (
                Segment::NseFo,
                vec![
                    future(INDEX_FUTURE, INDEX, "INDEX", DAY, one),
                    option(INDEX_CALL, INDEX, "INDEX", dec!(300), Side::Call, one),
                    future(SHARE_FUTURE, ACME, "ACME", DAY, one),
                    option(SHARE_CALL, ACME, "ACME", dec!(100), Side::Call, one),
                    option(SHARE_PUT, ACME, "ACME", dec!(100), Side::Put, one),
                    future(LATER_FUTURE, ACME, "ACME", LATER, one),
                ],
            ),
            (Segment::NseCash, vec![share(13, Some("BE")), share(SHARE, Some("EQ"))]),
            (Segment::BseCash, vec![share(SHARE_ON_BSE, None)]),
            (
                Segment::Mcx,
                vec![
                    option(GOLD_CALL, METAL, "GOLD", dec!(900), Side::Call, dec!(100)),
                    option(GOLD_PUT, METAL, "GOLD", dec!(900), Side::Put, dec!(100)),
                    future(LATER_GOLD, METAL, "GOLD", date(2027, 2, 5), dec!(100)),
                    future(GOLD, METAL, "GOLD", date(2027, 1, 5), dec!(100)),
                ],
            ),
            (Segment::NseCurrency, vec![future(DOLLAR, PAIR, "USDINR", DAY, dec!(1000))]),
        ];
        let price = |id, price: Decimal, underlying: Option<Decimal>| {
            let prices =
                ClosingPrices { close: Some(price), settlement: Some(price), underlying, ..Default::default() };
            (id, prices)
        };
        let underlying = |id, kind, symbol: &str| (id, Underlying { kind, symbol: symbol.into(), isin: None });
        let client = |code: &str, id: &str| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: vec![TradeId::everywhere(id)],
        };
        let snapshot = Snapshot {
            days: segments.into_iter().map(|(s, all)| (s, SegmentDay::new(DAY, DayState::Ready, all))).collect(),
            underlyings: HashMap::from([
                underlying(INDEX, UnderlyingKind::Index, "INDEX"),
                underlying(ACME, UnderlyingKind::Share, "ACME"),
                underlying(METAL, UnderlyingKind::Commodity, "GOLD"),
                underlying(PAIR, UnderlyingKind::Currency, "USDINR"),
            ]),
            clients: vec![client("C1", "T1"), client("C2", "T2")],
            ..Snapshot::default()
        };
        let closings = HashMap::from([
            price(INDEX_FUTURE, dec!(250), None),
            price(INDEX_CALL, dec!(0), Some(dec!(250))),
            price(SHARE_FUTURE, dec!(110), Some(dec!(110))),
            price(SHARE_CALL, dec!(10), Some(dec!(110))),
            price(SHARE_PUT, dec!(0), Some(dec!(110))),
            price(LATER_FUTURE, dec!(112), Some(dec!(110))),
            price(SHARE, dec!(110), None),
            price(SHARE_ON_BSE, dec!(109), None),
            price(GOLD, dec!(1000), None),
            price(LATER_GOLD, dec!(1010), None),
            price(DOLLAR, dec!(90), None),
        ]);
        EndOfDay { snapshot, closings, positions }
    }

    /// A position of `C1` with what it was worth less what it cost.
    pub fn held(day: &EndOfDay, contract: i64, quantity: i64, paid: Decimal) -> (Segment, ClosedPosition) {
        let (segment, c) = Endings::new(day).contract(contract).unwrap();
        let price = day.closings.get(&contract).and_then(|c| c.settlement);
        let month = price.map(|price| Decimal::from(quantity) * price * c.terms.multiplier - paid);
        let gains = month.map(|month| Gains { month, ..Gains::default() });
        let client = "C1".into();
        (segment, ClosedPosition { client, contract, quantity, bought: 0, sold: 0, paid, price, gains })
    }

    /// What becomes of `quantity` of a contract that ended.
    fn becomes(contract: i64, quantity: i64, change: impl Fn(&mut EndOfDay)) -> Becomes {
        let mut day = end_of_day(vec![]);
        change(&mut day);
        day.positions = vec![held(&day, contract, quantity, dec!(0))];
        let mut all = Endings::new(&day).settlements(|_| NEXT);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].contract, all[0].quantity), (contract, quantity));
        all.remove(0).becomes
    }

    #[test]
    fn r19_what_is_not_on_a_share_or_gold_is_settled_in_cash() {
        let same = |_: &mut EndOfDay| ();
        assert_eq!(becomes(INDEX_FUTURE, 5, same), Becomes::Cash(dec!(250)));
        assert_eq!(becomes(DOLLAR, -5, same), Becomes::Cash(dec!(90)));
        assert_eq!(becomes(INDEX_CALL, 5, same), Becomes::Nothing);
        let in_the_money = |day: &mut EndOfDay| day.closings.get_mut(&INDEX_CALL).unwrap().settlement = Some(dec!(7));
        assert_eq!(becomes(INDEX_CALL, 5, in_the_money), Becomes::Cash(dec!(7)));
    }

    #[test]
    fn r20_a_future_on_a_share_is_delivered_at_its_settlement_price() {
        let shares = |quantity| Becomes::Delivery { contract: SHARE, quantity, price: dec!(110) };
        assert_eq!(becomes(SHARE_FUTURE, 5, |_| ()), shares(5));
        assert_eq!(becomes(SHARE_FUTURE, -5, |_| ()), shares(-5));
    }

    #[test]
    fn r20_a_share_option_in_the_money_is_delivered_at_its_strike_and_another_one_is_worth_nothing() {
        let shares = |quantity| Becomes::Delivery { contract: SHARE, quantity, price: dec!(100) };
        assert_eq!(becomes(SHARE_CALL, 5, |_| ()), shares(5));
        assert_eq!(becomes(SHARE_CALL, -5, |_| ()), shares(-5), "who sold it gives the shares away");
        assert_eq!(becomes(SHARE_PUT, 5, |_| ()), Becomes::Nothing);
        let fallen = |day: &mut EndOfDay| day.closings.get_mut(&SHARE_PUT).unwrap().underlying = Some(dec!(90));
        assert_eq!(becomes(SHARE_PUT, 5, fallen), shares(-5));
        assert_eq!(becomes(SHARE_PUT, -5, fallen), shares(5));
        let at_the_strike =
            |day: &mut EndOfDay| day.closings.get_mut(&SHARE_CALL).unwrap().underlying = Some(dec!(100));
        assert_eq!(becomes(SHARE_CALL, 5, at_the_strike), Becomes::Nothing);
    }

    #[test]
    fn r20_without_the_price_in_the_option_line_the_close_of_the_share_counts() {
        let not_given = |day: &mut EndOfDay| day.closings.get_mut(&SHARE_CALL).unwrap().underlying = None;
        assert_eq!(
            becomes(SHARE_CALL, 5, not_given),
            Becomes::Delivery { contract: SHARE, quantity: 5, price: dec!(100) }
        );
        let nobody_knows = |day: &mut EndOfDay| {
            not_given(day);
            day.closings.remove(&SHARE);
        };
        assert!(matches!(becomes(SHARE_CALL, 5, nobody_knows), Becomes::Unknown(_)));
    }

    #[test]
    fn r20_a_share_that_only_bse_lists_is_delivered_there() {
        let only_bse = |day: &mut EndOfDay| {
            day.snapshot.days.remove(&Segment::NseCash);
        };
        assert_eq!(
            becomes(SHARE_FUTURE, 5, only_bse),
            Becomes::Delivery { contract: SHARE_ON_BSE, quantity: 5, price: dec!(110) }
        );
        let nowhere = |day: &mut EndOfDay| {
            only_bse(day);
            day.snapshot.days.remove(&Segment::BseCash);
        };
        assert!(matches!(becomes(SHARE_FUTURE, 5, nowhere), Becomes::Unknown(_)));
    }

    #[test]
    fn r21_an_option_on_gold_in_the_money_becomes_the_next_future_at_the_strike() {
        let future = |quantity| Becomes::Delivery { contract: GOLD, quantity, price: dec!(900) };
        assert_eq!(becomes(GOLD_CALL, 5, |_| ()), future(5));
        assert_eq!(becomes(GOLD_PUT, 5, |_| ()), Becomes::Nothing);
        let fallen = |day: &mut EndOfDay| day.closings.get_mut(&GOLD).unwrap().settlement = Some(dec!(850));
        assert_eq!(becomes(GOLD_CALL, 5, fallen), Becomes::Nothing);
        assert_eq!(becomes(GOLD_PUT, -5, fallen), future(5), "who sold a put gets the future");
        let no_price = |day: &mut EndOfDay| {
            day.closings.remove(&GOLD);
        };
        assert!(matches!(becomes(GOLD_CALL, 5, no_price), Becomes::Unknown(_)));
    }

    #[test]
    fn only_what_is_held_and_has_ended_is_settled() {
        let mut day = end_of_day(vec![]);
        day.positions = [(LATER_FUTURE, 5), (SHARE, 5), (INDEX_FUTURE, 0)]
            .map(|(contract, quantity)| held(&day, contract, quantity, dec!(10)))
            .to_vec();
        assert_eq!(Endings::new(&day).settlements(|_| NEXT), []);
    }
}
