//! The one price a position is valued at.

use market_data::Quote;
use reference::{ClosingPrices, Contract, Identity};
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSource {
    OfficialClose,
    LastTrade,
    /// Of an earlier day, because nothing else is known.
    EarlierTrade,
    /// What an option should cost, because nobody traded it today.
    Theoretical,
    /// Of the trading day before.
    PreviousSettlement,
    PreviousClose,
    /// Nobody has a price for the contract, so the position stands at what it cost and shows no gain or loss.
    OwnAverage,
}

impl PriceSource {
    pub fn in_words(self) -> &'static str {
        match self {
            Self::OfficialClose => "today's close",
            Self::LastTrade => "last trade",
            Self::EarlierTrade => "last trade of an earlier day",
            Self::Theoretical => "theoretical",
            Self::PreviousSettlement => "previous settlement",
            Self::PreviousClose => "previous close",
            Self::OwnAverage => "own average price, no other price is known",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValuationPrice {
    pub price: Decimal,
    pub from: PriceSource,
}

/// Works for any contract, held or not. `None` when there is no price at all, which must never be taken for zero.
pub fn valuation_price(contract: &Contract, quote: &Quote) -> Option<ValuationPrice> {
    let found = |price: Option<Decimal>, from| price.map(|price| ValuationPrice { price, from });
    let is_option = matches!(contract.identity, Identity::Option { .. });
    let last = found(quote.last, PriceSource::LastTrade);
    // the exchange gives an option that nobody traded a close too, and that close is worth little
    found(quote.official_close.filter(|_| quote.traded_today || !is_option), PriceSource::OfficialClose)
        .or(last.filter(|_| quote.traded_today))
        .or_else(|| found(quote.greeks.filter(|_| is_option).map(|g| g.theoretical), PriceSource::Theoretical))
        .or_else(|| previous_price(contract))
        .or_else(|| found(quote.last, PriceSource::EarlierTrade))
}

/// What the trading day before ended at, and what the MTM of the day starts from: the settlement price of a future or an
/// option, the closing price of a share. A derivative without a settlement price falls back to its closing price.
pub fn previous_price(contract: &Contract) -> Option<ValuationPrice> {
    ended_at(&contract.identity, contract.closing.as_ref()?)
}

/// The price a day ended at by the exchange's file of it.
pub fn ended_at(contract: &Identity, closing: &ClosingPrices) -> Option<ValuationPrice> {
    let close = closing.close.map(|price| ValuationPrice { price, from: PriceSource::PreviousClose });
    match contract {
        Identity::Cash { .. } => close,
        _ => closing.settlement.map(|price| ValuationPrice { price, from: PriceSource::PreviousSettlement }).or(close),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use market_data::{Greeks, VolatilityFrom};
    use reference::{Side, Terms};
    use rust_decimal::dec;

    use super::*;

    fn contract(identity: Identity) -> Contract {
        Contract {
            id: 1,
            identity,
            terms: Terms {
                token: 1,
                name: None,
                lot_size: 1,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: 1,
            closing: Some(ClosingPrices { close: Some(dec!(98)), settlement: Some(dec!(99)), ..Default::default() }),
        }
    }

    fn option() -> Contract {
        let expiry = date(2027, 1, 5);
        contract(Identity::Option { symbol: "INDEX".into(), expiry, strike: dec!(25000), side: Side::Call })
    }

    fn share() -> Contract {
        contract(Identity::Cash { symbol: "SHARE".into(), series: None })
    }

    fn quote() -> Quote {
        Quote {
            last: Some(dec!(101)),
            traded_today: true,
            official_close: None,
            greeks: Some(Greeks {
                volatility: 0.12,
                volatility_from: VolatilityFrom::YesterdaysClose,
                underlying_traded_today: true,
                delta: 0.5,
                gamma: 0.01,
                theta: -2.5,
                vega: 3.0,
                theoretical: dec!(100),
            }),
            ..Quote::default()
        }
    }

    fn price(contract: &Contract, quote: &Quote) -> (Decimal, PriceSource) {
        let found = valuation_price(contract, quote).unwrap();
        (found.price, found.from)
    }

    #[test]
    fn v1_todays_official_close_comes_first_but_not_for_an_option_that_did_not_trade() {
        let closed = Quote { official_close: Some(dec!(102)), ..quote() };
        assert_eq!(price(&option(), &closed), (dec!(102), PriceSource::OfficialClose));
        let untraded = Quote { traded_today: false, ..closed };
        assert_eq!(price(&share(), &untraded), (dec!(102), PriceSource::OfficialClose));
        assert_eq!(price(&option(), &untraded), (dec!(100), PriceSource::Theoretical));
    }

    #[test]
    fn v2_the_last_trade_counts_only_if_it_is_from_today() {
        assert_eq!(price(&option(), &quote()), (dec!(101), PriceSource::LastTrade));
        let yesterday = Quote { traded_today: false, ..quote() };
        assert_eq!(price(&share(), &yesterday).1, PriceSource::PreviousClose);
    }

    #[test]
    fn v3_an_option_that_did_not_trade_has_its_theoretical_price() {
        let untraded = Quote { traded_today: false, ..quote() };
        assert_eq!(price(&option(), &untraded), (dec!(100), PriceSource::Theoretical));
    }

    #[test]
    fn v4_without_anything_from_today_the_previous_settlement_or_close_counts() {
        let nothing = Quote::default();
        assert_eq!(price(&option(), &nothing), (dec!(99), PriceSource::PreviousSettlement));
        assert_eq!(price(&share(), &nothing), (dec!(98), PriceSource::PreviousClose));
        let mut unsettled = option();
        unsettled.closing.as_mut().unwrap().settlement = None;
        assert_eq!(price(&unsettled, &nothing), (dec!(98), PriceSource::PreviousClose));
    }

    #[test]
    fn v5_after_that_the_last_trade_of_an_earlier_day_counts_and_no_price_is_never_zero() {
        let unknown = Contract { closing: None, ..share() };
        let earlier = Quote { traded_today: false, ..quote() };
        assert_eq!(price(&unknown, &earlier), (dec!(101), PriceSource::EarlierTrade));
        assert_eq!(valuation_price(&unknown, &Quote::default()), None);
        let empty = Contract { closing: Some(ClosingPrices::default()), ..share() };
        assert_eq!(valuation_price(&empty, &Quote::default()), None);
    }
}
