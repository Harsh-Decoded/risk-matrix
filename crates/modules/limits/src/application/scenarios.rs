//! What positions would gain if a scenario came true now.

use jiff::Timestamp;
use market_data::Market;
use positions::{HeldContract, Live};
use rust_decimal::prelude::ToPrimitive;

use crate::domain::scenario::Shocks;

/// The gain of a position is its quantity times this, whoever holds it. So each contract is calculated once.
#[derive(Debug, Clone, PartialEq)]
pub struct ContractGains {
    pub contract: i64,
    /// In rupees for quantity 1, one for each scenario. `None` when the price, the volatility or the rate of the
    /// currency is not known.
    pub gains: Option<Vec<f64>>,
}

/// For the contracts that these clients hold, or that anybody holds.
pub fn scenario_gains(
    live: &Live,
    market: &Market,
    scenarios: &[Shocks],
    clients: Option<&[String]>,
    now: Timestamp,
) -> Vec<ContractGains> {
    let underlyings = &live.snapshot().underlyings;
    let gains = |held: &HeldContract<'_>| {
        let symbol = &underlyings.get(&held.contract.underlying_id)?.symbol;
        let shocks: Vec<_> = scenarios.iter().map(|scenario| scenario.of(symbol)).collect();
        let rupees = (held.basis.multiplier * held.basis.rupees_per_unit?).to_f64()?;
        let price = held.mark.price.and_then(|p| p.price.to_f64());
        let of_one = market.gains(held.contract.id, price, &shocks, now)?;
        let in_rupees: Vec<f64> = of_one.into_iter().map(|gain| gain * rupees).collect();
        in_rupees.iter().all(|gain| gain.is_finite()).then_some(in_rupees)
    };
    let held = live.held_contracts(clients);
    held.iter().map(|held| ContractGains { contract: held.contract.id, gains: gains(held) }).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use jiff::civil::{Date, date};
    use kernel::{Segment, ist};
    use market_data::{Quote, Shock};
    use positions::{Opening, OpeningLine};
    use reference::{
        ClosingPrices, Contract, DayState, Identity, SegmentDay, Side, Snapshot, Terms, Underlying, UnderlyingKind,
    };
    use rust_decimal::{Decimal, dec};

    use super::*;

    const DAY: Date = date(2026, 12, 29);

    #[test]
    fn a_gain_is_in_rupees_for_one_and_an_option_without_volatility_has_none() {
        let expiry = date(2027, 1, 28);
        let future = |symbol: &str| Identity::Future { symbol: symbol.into(), expiry };
        let call = Identity::Option { symbol: "ALPHA".into(), expiry, strike: dec!(100), side: Side::Call };
        let contract = |id, identity, underlying_id, multiplier| Contract {
            id,
            identity,
            terms: Terms {
                token: id,
                name: None,
                lot_size: 1,
                multiplier,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id,
            closing: Some(ClosingPrices { settlement: Some(dec!(90)), ..Default::default() }),
        };
        let contracts = vec![
            contract(11, future("ALPHA"), 1, dec!(1)),
            contract(12, call, 1, dec!(1)),
            contract(13, future("BETA"), 2, dec!(1000)),
        ];
        let underlying = |symbol: &str| Underlying { kind: UnderlyingKind::Share, symbol: symbol.into(), isin: None };
        let snapshot = Arc::new(Snapshot {
            days: [(Segment::NseFo, SegmentDay::new(DAY, DayState::Ready, contracts))].into(),
            underlyings: [(1, underlying("ALPHA")), (2, underlying("BETA"))].into(),
            ..Snapshot::default()
        });
        let line = |client: &str, contract| {
            let (client, cost) = (client.to_string(), dec!(900));
            OpeningLine { client, contract, quantity: 10, cost }
        };
        let lines = vec![line("C1", 11), line("C1", 12), line("C2", 13)];
        let opening = Opening { day: DAY, lines, booked: vec![], unrecognised: vec![] };
        let mut live = Live::new(Arc::clone(&snapshot), &opening, &[], &Default::default(), None);
        let quote = |last| Quote { last: Some(last), traded_today: true, ..Quote::default() };
        let quotes = [(11, quote(dec!(80))), (12, quote(dec!(5))), (13, quote(dec!(2)))];
        let market = Market::made_up(snapshot, quotes);
        live.revalue(&market);

        let shock = |price| Shock { price, volatility: 0.0 };
        let scenarios = [Shocks { usual: shock(-0.1), own: [("BETA".to_string(), shock(0.5))].into() }];
        let gains = |clients: Option<&[String]>| {
            let mut found = scenario_gains(&live, &market, &scenarios, clients, ist::at(DAY, 10, 0));
            found.sort_unstable_by_key(|of| of.contract);
            found.into_iter().map(|of| (of.contract, of.gains)).collect::<Vec<_>>()
        };
        assert_eq!(gains(None), [(11, Some(vec![-8.0])), (12, None), (13, Some(vec![1000.0]))]);
        assert_eq!(gains(Some(&["C2".into()])), [(13, Some(vec![1000.0]))], "r2: nothing of other clients");
    }
}
