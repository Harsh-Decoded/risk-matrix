//! The exchanges' percentages of one day, and which of them a contract takes.

use std::collections::HashMap;

use jiff::civil::Date;
use reference::Identity;
use rust_decimal::Decimal;

use crate::domain::commodity::CommodityRate;
use crate::domain::cross::{BasketLine, PairLine};
use crate::domain::exposure::{ExposureRate, Listed};

/// The cash margin of a share in one series: value at risk, extreme loss and ad hoc margin together, in percent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashRate {
    pub symbol: String,
    pub series: Option<String>,
    pub isin: Option<String>,
    pub percent: Decimal,
}

/// Series in the order in which one of them speaks for a share that is known only by its ISIN.
const MAIN_SERIES: [&str; 2] = ["EQ", "BE"];

/// Cash rates, found by what a contract file says about a share.
#[derive(Debug, Default)]
pub struct CashRates {
    by_symbol: HashMap<(String, Option<String>), Decimal>,
    by_isin: HashMap<String, (usize, Decimal)>,
}

impl CashRates {
    pub fn new(rates: impl IntoIterator<Item = CashRate>) -> Self {
        let mut out = Self::default();
        for CashRate { symbol, series, isin, percent } in rates {
            let rank = MAIN_SERIES.iter().position(|s| series.as_deref() == Some(*s)).unwrap_or(MAIN_SERIES.len());
            if let Some(isin) = isin {
                let known = out.by_isin.entry(isin).or_insert((rank, percent));
                if rank < known.0 {
                    *known = (rank, percent);
                }
            }
            out.by_symbol.insert((symbol, series), percent);
        }
        out
    }

    /// The rate of a contract of the cash segment. BSE's shares are looked up by their ISIN, because the exchanges do
    /// not give one share the same symbol.
    pub fn of(&self, identity: &Identity, isin: Option<&str>) -> Option<Decimal> {
        let Identity::Cash { symbol, series } = identity else { return None };
        let exact = series.as_ref().and_then(|_| self.by_symbol.get(&(symbol.clone(), series.clone())).copied());
        exact.or_else(|| self.of_share(isin?))
    }

    pub fn of_share(&self, isin: &str) -> Option<Decimal> {
        self.by_isin.get(isin).map(|(_, percent)| *percent)
    }
}

/// Every percentage that the calculation needs apart from the SPAN files, under the names that the exchanges use.
#[derive(Debug, Default)]
pub struct Rates {
    /// By symbol on NSE.
    pub shares: HashMap<String, ExposureRate>,
    /// For selling single options on NSE, where the clearing corporation's list for its members is at hand.
    pub options: HashMap<Identity, Listed>,
    /// By currency pair.
    pub currencies: HashMap<String, ExposureRate>,
    /// By symbol and expiry of the future.
    pub commodities: HashMap<(String, Date), CommodityRate>,
    pub cash: CashRates,
    /// What may offset what in cross margin.
    pub baskets: Vec<BasketLine>,
    pub pairs: Vec<PairLine>,
}

/// Puts the two lines of each share together. Without the one for far options their rate is not known: the line was
/// damaged, or the file cut off.
pub fn share_rates(lines: impl IntoIterator<Item = (String, bool, Decimal)>) -> HashMap<String, ExposureRate> {
    let (mut normal, mut far) = (HashMap::new(), HashMap::new());
    for (symbol, is_for_far_options, percent) in lines {
        if is_for_far_options { &mut far } else { &mut normal }.insert(symbol, percent);
    }
    let rate = |(symbol, percent): (String, Decimal)| {
        let far_option = far.get(&symbol).map(|far| percent.max(*far));
        (symbol, ExposureRate { future: percent, spread: percent, sold_option: percent, far_option })
    };
    normal.into_iter().map(rate).collect()
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    fn rate(symbol: &str, series: &str, isin: &str, percent: Decimal) -> CashRate {
        CashRate { symbol: symbol.into(), series: Some(series.into()), isin: Some(isin.into()), percent }
    }

    #[test]
    fn r8_a_share_takes_the_rate_of_its_series_and_on_bse_that_of_its_isin() {
        let rates = CashRates::new([
            rate("ALPHA", "BL", "INE1", dec!(30)),
            rate("ALPHA", "EQ", "INE1", dec!(16)),
            rate("ALPHA", "BE", "INE1", dec!(20)),
        ]);
        let nse = |series: &str| Identity::Cash { symbol: "ALPHA".into(), series: Some(series.into()) };
        assert_eq!(rates.of(&nse("BL"), Some("INE1")), Some(dec!(30)));
        assert_eq!(rates.of(&nse("XX"), Some("INE1")), Some(dec!(16)), "the main series speaks for the share");
        let bse = Identity::Cash { symbol: "ALPHALTD".into(), series: None };
        assert_eq!(rates.of(&bse, Some("INE1")), Some(dec!(16)));
        assert_eq!(rates.of(&bse, Some("INE2")), None, "e4: no rate is not a rate of zero");
        assert_eq!(rates.of(&bse, None), None);
    }

    #[test]
    fn the_rate_for_far_options_is_never_below_the_normal_one() {
        let lines = [("ALPHA".to_string(), true, dec!(5.25)), ("ALPHA".to_string(), false, dec!(3.5))];
        let rates = share_rates(lines.into_iter().chain([("BETA".to_string(), false, dec!(4))]));
        assert_eq!((rates["ALPHA"].future, rates["ALPHA"].far_option), (dec!(3.5), Some(dec!(5.25))));
        assert_eq!(rates["BETA"].far_option, None, "e4: it is not known");
        let lower = share_rates([("ALPHA".to_string(), true, dec!(3)), ("ALPHA".to_string(), false, dec!(3.5))]);
        assert_eq!(lower["ALPHA"].far_option, Some(dec!(3.5)));
    }
}
