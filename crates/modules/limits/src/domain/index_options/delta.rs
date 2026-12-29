//! How many futures one option acts like in the exchanges' count of positions. They publish the formula: Black and
//! Scholes with the index itself, the volatility of the day before, and the interest rate of the central bank.

use jiff::Timestamp;
use market_data::Moment;
use reference::Side;

/// The repo rate of the Reserve Bank of India, 6 % since December 2026. The exchanges take the newest one. Half a point
/// more or less changes the count of an option with a month to go by 1 % at most.
const INTEREST: f64 = 0.06;

const MINUTES_A_YEAR: f64 = 365.0 * 24.0 * 60.0;

/// What the formula needs to know about an option.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndexOption {
    /// The permanent number of the index.
    pub index: i64,
    pub side: Side,
    pub strike: f64,
    pub expiry: Timestamp,
}

impl IndexOption {
    /// Seconds do not count: the exchanges go by the minute that has begun. `volatility` is 0.12 for 12 % a year.
    pub fn delta(&self, index_value: f64, volatility: f64, now: Timestamp) -> f64 {
        let minutes = (self.expiry.as_second() - now.as_second().div_euclid(60) * 60) / 60;
        let years = minutes as f64 / MINUTES_A_YEAR;
        let forward = index_value * (INTEREST * years).exp();
        Moment { side: self.side, strike: self.strike, forward, years }.moves(volatility).delta
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::ist;

    use super::*;

    /// Worked out by hand with the published formula.
    const CALL_AT_THE_MONEY: f64 = 0.528_668_545_561;
    const CALL_ABOVE: f64 = 0.112_574_821_450;

    #[test]
    fn r25_an_option_counts_as_the_exchanges_formula_says() {
        let of = |side, strike| IndexOption { index: 1, side, strike, expiry: ist::at(date(2026, 12, 29), 15, 30) };
        // 8,670 minutes to go, as in the first example of the exchange's circular
        let now = ist::at(date(2026, 12, 23), 15, 0) + jiff::SignedDuration::from_secs(5);
        for (side, strike, expected) in [
            (Side::Call, 25_000.0, CALL_AT_THE_MONEY),
            (Side::Put, 25_000.0, CALL_AT_THE_MONEY - 1.0),
            (Side::Call, 25_500.0, CALL_ABOVE),
        ] {
            let delta = of(side, strike).delta(25_000.0, 0.12, now);
            assert!((delta - expected).abs() < 1e-9, "{side:?} {strike}: {delta}");
        }
    }
}
