//! What a contract closed at.

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;

use crate::domain::contract::{Identity, Side};

/// A price that the exchange did not give stays empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClosingPrices {
    pub close: Option<Decimal>,
    pub previous_close: Option<Decimal>,
    pub settlement: Option<Decimal>,
    pub underlying: Option<Decimal>,
    pub open_interest: Option<i64>,
}

impl ClosingPrices {
    /// The same prices after something happened to all of them.
    pub fn changed(&self, price: impl Fn(Decimal) -> Decimal) -> Self {
        Self {
            close: self.close.map(&price),
            previous_close: self.previous_close.map(&price),
            settlement: self.settlement.map(&price),
            underlying: self.underlying.map(&price),
            open_interest: self.open_interest,
        }
    }
}

/// One usable line of a closing price file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingLine {
    pub date: Date,
    pub identity: Identity,
    pub token: i64,
    pub isin: Option<String>,
    pub prices: ClosingPrices,
}

/// The closing value of an index, under the name its exchange gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexLine {
    pub date: Date,
    pub name: String,
    pub close: Decimal,
}

/// On its last day an option is worth what it is in the money, against the underlying's final price. The exchanges'
/// files do not say so: in the settlement column, and at BSE in the closing column too, they give the price of the
/// underlying instead. Without that price nothing usable is left, except the close of a commodity option: MCX need not
/// name the price of the future, and its option turns into that future.
pub fn correct_expiring_option(segment: Segment, identity: &Identity, date: Date, prices: &mut ClosingPrices) {
    let Identity::Option { expiry, strike, side, .. } = identity else { return };
    if *expiry != date {
        return;
    }
    let value = prices.underlying.map(|price| {
        let gain = match side {
            Side::Call => price - strike,
            Side::Put => strike - price,
        };
        gain.max(Decimal::ZERO)
    });
    if segment != Segment::Mcx || value.is_some() {
        prices.close = value;
    }
    prices.settlement = value;
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    fn closing(
        segment: Segment,
        side: Side,
        strike: Decimal,
        day: Date,
        underlying: Option<Decimal>,
    ) -> (Option<Decimal>, Option<Decimal>) {
        let identity = Identity::Option { symbol: "SENSEX".into(), expiry: date(2026, 11, 12), strike, side };
        let mut p = ClosingPrices {
            close: Some(dec!(81911.01)),
            settlement: Some(dec!(81911.01)),
            underlying,
            ..Default::default()
        };
        correct_expiring_option(segment, &identity, day, &mut p);
        (p.close, p.settlement)
    }

    #[test]
    fn an_expiring_option_closes_at_what_it_is_in_the_money() {
        let last_day = date(2026, 11, 12);
        let at = Some(dec!(81911.01));
        for segment in [Segment::NseFo, Segment::NseCurrency, Segment::BseFo, Segment::Mcx] {
            let worth = |side, strike| closing(segment, side, strike, last_day, at);
            assert_eq!(worth(Side::Call, dec!(84000)), (Some(dec!(0)), Some(dec!(0))));
            assert_eq!(worth(Side::Call, dec!(81900)), (Some(dec!(11.01)), Some(dec!(11.01))));
            assert_eq!(worth(Side::Put, dec!(83400)), (Some(dec!(1488.99)), Some(dec!(1488.99))));
        }
    }

    #[test]
    fn an_expiring_option_without_the_price_of_its_underlying_has_no_close_but_on_mcx() {
        let without = |segment| closing(segment, Side::Call, dec!(84000), date(2026, 11, 12), None);
        assert_eq!(without(Segment::BseFo), (None, None));
        assert_eq!(without(Segment::Mcx), (Some(dec!(81911.01)), None));
    }

    #[test]
    fn before_its_last_day_an_option_keeps_the_prices_of_the_file() {
        let before = closing(Segment::BseFo, Side::Call, dec!(84000), date(2026, 11, 11), Some(dec!(80000)));
        assert_eq!(before, (Some(dec!(81911.01)), Some(dec!(81911.01))));
    }
}
