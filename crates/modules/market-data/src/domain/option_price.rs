//! What an option is worth and how its price moves, after Black (1976): measured against the price for delivery at its
//! expiry. That price already contains interest and dividends, so neither appears here.

use reference::Side;

/// Below and above these no option trades, so a price that needs such a volatility is not one to calculate with.
const LOWEST: f64 = 0.001;
const HIGHEST: f64 = 5.0;
const DAYS_A_YEAR: f64 = 365.0;

/// An option at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub side: Side,
    pub strike: f64,
    /// Price for delivery at the expiry.
    pub forward: f64,
    /// Until the expiry.
    pub years: f64,
}

/// How the price moves when one thing changes, for one unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moves {
    pub delta: f64,
    pub gamma: f64,
    /// For one calendar day.
    pub theta: f64,
    /// For one point of volatility, such as from 12% to 13%.
    pub vega: f64,
}

/// How far prices move at once. -0.1 is 10% down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shock {
    pub price: f64,
    /// Of the volatility itself: 0.2 makes 15% of it 18%.
    pub volatility: f64,
}

impl Moment {
    /// What exercising it now would bring.
    pub fn exercise_value(&self) -> f64 {
        match self.side {
            Side::Call => (self.forward - self.strike).max(0.0),
            Side::Put => (self.strike - self.forward).max(0.0),
        }
    }

    fn expired(&self) -> bool {
        self.years <= 0.0
    }

    /// The two arguments of the normal distribution, usually called d1 and d2.
    fn distances(&self, volatility: f64) -> (f64, f64) {
        let spread = volatility * self.years.sqrt();
        let d1 = (self.forward / self.strike).ln() / spread + spread / 2.0;
        (d1, d1 - spread)
    }

    pub fn price(&self, volatility: f64) -> f64 {
        if self.expired() {
            return self.exercise_value();
        }
        let (d1, d2) = self.distances(volatility);
        match self.side {
            Side::Call => self.forward * normal(d1) - self.strike * normal(d2),
            Side::Put => self.strike * normal(-d2) - self.forward * normal(-d1),
        }
    }

    /// How much more it would be worth after `shock`.
    pub fn gain(&self, volatility: f64, shock: Shock) -> f64 {
        let after = Self { forward: self.forward * (1.0 + shock.price), ..*self };
        after.price(volatility * (1.0 + shock.volatility)) - self.price(volatility)
    }

    pub fn moves(&self, volatility: f64) -> Moves {
        if self.expired() {
            let delta = match self.side {
                Side::Call if self.forward > self.strike => 1.0,
                Side::Put if self.forward < self.strike => -1.0,
                _ => 0.0,
            };
            return Moves { delta, gamma: 0.0, theta: 0.0, vega: 0.0 };
        }
        let (d1, _) = self.distances(volatility);
        let density = (-d1 * d1 / 2.0).exp() / std::f64::consts::TAU.sqrt();
        let root = self.years.sqrt();
        Moves {
            delta: match self.side {
                Side::Call => normal(d1),
                Side::Put => -normal(-d1),
            },
            gamma: density / (self.forward * volatility * root),
            theta: -self.forward * density * volatility / (2.0 * root) / DAYS_A_YEAR,
            vega: self.forward * density * root / 100.0,
        }
    }

    /// The volatility that explains `price`. `None` when no sensible one does, for example when the price is below the
    /// exercise value.
    pub fn implied_volatility(&self, price: f64) -> Option<f64> {
        if self.expired() || self.forward <= 0.0 || self.strike <= 0.0 {
            return None;
        }
        // The call and the put of a strike have the same time value. The one out of the money is worth nothing else,
        // which keeps all digits when the other one is deep in the money.
        let time_value = price - self.exercise_value();
        let side = if self.forward > self.strike { Side::Put } else { Side::Call };
        let option = Moment { side, ..*self };
        let (mut low, mut high) = (LOWEST, HIGHEST);
        if !(option.price(low)..=option.price(high)).contains(&time_value) {
            return None;
        }
        let mut guess = 0.2;
        for _ in 0..100 {
            let miss = option.price(guess) - time_value;
            if miss > 0.0 {
                high = guess;
            } else {
                low = guess;
            }
            // Newton's step, or the middle when it leaves the range that is left
            let step = guess - miss / (option.moves(guess).vega * 100.0);
            let next = if step > low && step < high { step } else { (low + high) / 2.0 };
            if (next - guess).abs() < 1e-9 {
                return Some(next);
            }
            guess = next;
        }
        Some(guess)
    }
}

/// Share of the normal distribution below `x`, exact to about 15 decimals (Hart 1968, in the form of West 2005).
fn normal(x: f64) -> f64 {
    const ABOVE: [f64; 7] = [
        3.52624965998911e-2,
        0.700383064443688,
        6.37396220353165,
        33.912866078383,
        112.079291497871,
        221.213596169931,
        220.206867912376,
    ];
    const BELOW: [f64; 8] = [
        8.83883476483184e-2,
        1.75566716318264,
        16.064177579207,
        86.7807322029461,
        296.564248779674,
        637.333633378831,
        793.826512519948,
        440.413735824752,
    ];
    let away = x.abs();
    let tail = if away > 37.0 {
        0.0
    } else {
        let density = (-away * away / 2.0).exp();
        if away < 7.07106781186547 {
            let sum = |of: &[f64]| of.iter().fold(0.0, |sum, factor| sum * away + factor);
            density * sum(&ABOVE) / sum(&BELOW)
        } else {
            let fraction = away + 1.0 / (away + 2.0 / (away + 3.0 / (away + 4.0 / (away + 0.65))));
            density / fraction / std::f64::consts::TAU.sqrt()
        }
    };
    if x > 0.0 { 1.0 - tail } else { tail }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, within: f64) {
        assert!((a - b).abs() <= within, "{a} is not {b}");
    }

    #[test]
    fn the_normal_distribution_matches_its_tables() {
        near(normal(0.0), 0.5, 1e-15);
        near(normal(1.0), 0.841344746068543, 1e-14);
        near(normal(-1.96), 0.024997895148220, 1e-14);
        near(normal(-8.0) * 1e16, 6.22096057427178, 1e-6);
        assert_eq!((normal(40.0), normal(-40.0)), (1.0, 0.0));
    }

    /// Hull, Options, Futures and Other Derivatives: a share at 42, strike 40, half a year, 20%, interest 10%. The call is
    /// worth 4.76 and the put 0.81. Interest moves the share to its forward price, and the results to today.
    #[test]
    fn a_textbook_option_has_its_textbook_price() {
        let growth = (0.10f64 * 0.5).exp();
        let option = |side| Moment { side, strike: 40.0, forward: 42.0 * growth, years: 0.5 };
        near(option(Side::Call).price(0.2) / growth, 4.76, 0.005);
        near(option(Side::Put).price(0.2) / growth, 0.81, 0.005);
        near(option(Side::Call).moves(0.2).delta, 0.7791, 0.0001);
    }

    fn at_the_money(side: Side) -> Moment {
        Moment { side, strike: 24_000.0, forward: 24_060.0, years: 7.0 / 365.0 }
    }

    #[test]
    fn greeks_are_what_a_small_change_does_to_the_price() {
        for side in [Side::Call, Side::Put] {
            let (o, volatility) = (at_the_money(side), 0.13);
            let m = o.moves(volatility);
            let at_forward = |by: f64| Moment { forward: o.forward + by, ..o }.price(volatility);
            near(m.delta, (at_forward(0.5) - at_forward(-0.5)) / 1.0, 1e-6);
            near(m.gamma, (at_forward(5.0) - 2.0 * at_forward(0.0) + at_forward(-5.0)) / 25.0, 1e-7);
            near(m.vega, o.price(volatility + 0.005) - o.price(volatility - 0.005), 1e-3);
            let hour = 1.0 / 365.0 / 24.0;
            let later = Moment { years: o.years - hour, ..o };
            near(m.theta, (later.price(volatility) - o.price(volatility)) * 24.0, 0.05);
        }
    }

    #[test]
    fn the_volatility_of_a_price_gives_the_price_back() {
        for side in [Side::Call, Side::Put] {
            for strike in [20_000.0, 23_500.0, 24_000.0, 24_500.0, 27_000.0] {
                for volatility in [0.05, 0.13, 0.6, 2.0] {
                    let o = Moment { strike, ..at_the_money(side) };
                    let price = o.price(volatility);
                    // without any time value left there is nothing to read a volatility from
                    if price - o.exercise_value() > 0.001 {
                        near(o.implied_volatility(price).unwrap(), volatility, 1e-6);
                    }
                }
            }
        }
    }

    #[test]
    fn a_price_that_no_volatility_explains_gives_none() {
        let call = Moment { strike: 23_000.0, ..at_the_money(Side::Call) };
        assert_eq!(call.implied_volatility(1_059.0), None, "below the exercise value of 1060");
        assert_eq!(call.implied_volatility(30_000.0), None, "above the price of the underlying");
        assert_eq!(Moment { forward: -5.0, ..call }.implied_volatility(10.0), None);
        assert_eq!(Moment { years: 0.0, ..call }.implied_volatility(1_100.0), None);
    }

    #[test]
    fn a_shock_moves_the_underlying_and_the_volatility_together() {
        let (call, volatility) = (at_the_money(Side::Call), 0.13);
        let shock = |price, volatility| Shock { price, volatility };
        assert_eq!(call.gain(volatility, shock(0.0, 0.0)), 0.0);
        let after = Moment { forward: 24_060.0 * 0.9, ..call }.price(0.156);
        near(call.gain(volatility, shock(-0.1, 0.2)), after - call.price(volatility), 1e-9);
        // so far in the money the call gains what the underlying gains, less its time value
        near(call.gain(volatility, shock(0.2, 0.0)), 24_060.0 * 1.2 - 24_000.0 - call.price(volatility), 1e-6);
    }

    #[test]
    fn an_expired_option_is_worth_its_exercise_value() {
        let gone = |side, strike| Moment { side, strike, forward: 24_060.0, years: 0.0 };
        assert_eq!(gone(Side::Call, 24_000.0).price(0.1), 60.0);
        assert_eq!(gone(Side::Call, 24_000.0).moves(0.1), Moves { delta: 1.0, gamma: 0.0, theta: 0.0, vega: 0.0 });
        assert_eq!(gone(Side::Put, 24_100.0).moves(0.1).delta, -1.0);
        assert_eq!(gone(Side::Put, 24_000.0).moves(0.1).delta, 0.0);
    }

    /// Choice 1 of brief P-2: an option at 17.54 at 14:00 on its last day, with an hour and a half left.
    #[test]
    fn on_the_last_day_hours_matter() {
        let left =
            |hours: f64| Moment { side: Side::Call, strike: 24_000.0, forward: 24_000.0, years: hours / 24.0 / 365.0 };
        near(left(1.5).implied_volatility(17.54).unwrap(), 0.140, 0.001);
        near(left(9.0).implied_volatility(17.54).unwrap(), 0.057, 0.001);
    }
}
