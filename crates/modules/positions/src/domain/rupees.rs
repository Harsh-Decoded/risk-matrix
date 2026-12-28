//! What one unit of a contract's currency is worth in rupees.

use kernel::Segment;
use reference::{Contract, Snapshot};
use rust_decimal::{Decimal, dec};

const RUPEE: &str = "INR";

/// Everything is quoted in rupees but a few currency pairs, such as EURUSD. For those it is the reference rate of the day
/// before, which every contract on that currency carries. `None` when it is not known.
pub fn rupees_per_unit(snapshot: &Snapshot, segment: Segment, contract: &Contract) -> Option<Decimal> {
    if segment != Segment::NseCurrency {
        return Some(Decimal::ONE);
    }
    match quoted_in(contract.identity.symbol()) {
        // the exchange lists interest rate futures in this segment too, and those are in rupees
        None | Some(RUPEE) => Some(Decimal::ONE),
        Some(currency) => reference_rate(snapshot, currency),
    }
}

/// `EURUSD` is quoted in `USD`.
fn quoted_in(pair: &str) -> Option<&str> {
    let is_pair = pair.len() == 6 && pair.bytes().all(|b| b.is_ascii_uppercase());
    let currency = is_pair.then(|| &pair[3..])?;
    matches!(currency, RUPEE | "USD" | "EUR" | "GBP" | "JPY").then_some(currency)
}

fn reference_rate(snapshot: &Snapshot, currency: &str) -> Option<Decimal> {
    let pair = format!("{currency}{RUPEE}");
    let contracts = snapshot.days.get(&Segment::NseCurrency)?.contracts();
    let rate = contracts
        .iter()
        .filter(|c| c.identity.symbol() == pair)
        .find_map(|c| c.closing.as_ref()?.underlying.filter(|r| *r > Decimal::ZERO))?;
    // the rate of the yen is for a hundred of them
    Some(if currency == "JPY" { rate / dec!(100) } else { rate })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{ClosingPrices, DayState, Identity, SegmentDay, Terms};

    use super::*;

    fn future(id: i64, symbol: &str, underlying: Option<Decimal>) -> Contract {
        Contract {
            id,
            identity: Identity::Future { symbol: symbol.into(), expiry: date(2027, 1, 27) },
            terms: Terms {
                token: id,
                name: None,
                lot_size: 1,
                multiplier: dec!(1000),
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: id,
            closing: Some(ClosingPrices { underlying, ..ClosingPrices::default() }),
        }
    }

    #[test]
    fn m4_a_pair_in_another_currency_is_converted_with_the_reference_rate_of_the_day_before() {
        let contracts = vec![
            future(1, "USDINR", Some(dec!(84.5))),
            future(2, "JPYINR", Some(dec!(55))),
            future(3, "EURUSD", Some(dec!(1.08))),
            future(4, "USDJPY", Some(dec!(153))),
            future(5, "GBPINR", None),
            future(6, "EURGBP", None),
        ];
        let day = SegmentDay::new(date(2026, 12, 29), DayState::Ready, contracts);
        let snapshot = Snapshot { days: [(Segment::NseCurrency, day)].into(), ..Snapshot::default() };
        let rate = |at: usize| {
            let contract = &snapshot.days[&Segment::NseCurrency].contracts()[at];
            rupees_per_unit(&snapshot, Segment::NseCurrency, contract)
        };
        assert_eq!((rate(0), rate(2), rate(3)), (Some(dec!(1)), Some(dec!(84.5)), Some(dec!(0.55))));
        assert_eq!(rate(5), None, "no rate is no rate, and not one");
        let elsewhere = future(7, "ABCUSD", None);
        assert_eq!(rupees_per_unit(&snapshot, Segment::NseCash, &elsewhere), Some(Decimal::ONE));
    }
}
