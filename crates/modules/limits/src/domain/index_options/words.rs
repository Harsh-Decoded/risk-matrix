//! What an alert about the options of an index says.

use jiff::Timestamp;
use kernel::ist;
use rust_decimal::Decimal;

use super::limits::IndexSide;
use super::watch::State;
use crate::domain::words::{crore, percent};

/// A position in the options of one index against one limit.
#[derive(Debug, Clone, Copy)]
pub struct Measured<'a> {
    pub index: &'a str,
    pub side: IndexSide,
    /// Rupees, never below zero.
    pub value: Decimal,
    /// The same.
    pub limit: Decimal,
    /// Whether our delta had to be used, because the exchange has no volatility for the index.
    pub is_estimate: bool,
    /// Whether options of the index end today, held or not. A breach is dearer then.
    pub expires_today: bool,
}

impl Measured<'_> {
    pub fn is_over(&self) -> bool {
        self.value > self.limit
    }

    /// In %. `None` for a limit of zero.
    pub fn share(&self) -> Option<Decimal> {
        self.value.checked_div(self.limit)?.checked_mul(Decimal::ONE_HUNDRED)
    }

    fn title(&self) -> String {
        let side = match self.side {
            IndexSide::Net => "net",
            IndexSide::Long => "long side",
            IndexSide::Short => "short side",
        };
        format!("{} options, {side}: {}", self.index, crore(self.value, self.is_over()))
    }

    fn allowed(&self) -> String {
        crore(self.limit, false)
    }

    fn doubt(&self) -> &'static str {
        if self.is_estimate { "; an estimate, because the exchange has no volatility for the index" } else { "" }
    }

    /// Close to the limit.
    pub fn near(&self) -> String {
        let share = self.share().map(percent).unwrap_or_default();
        format!("{}, {share} of the {} allowed{}", self.title(), self.allowed(), self.doubt())
    }

    /// Over the limit now or in the last minutes.
    pub fn during_the_day(&self, state: State) -> String {
        let what = match state {
            State::Within => String::new(),
            State::Over { since, until } => {
                format!(", since {}; still over at {} it can count as a breach", clock(since), clock(until))
            }
            State::LikelyBreach { since } => {
                let deposit =
                    if self.expires_today { ", which costs a deposit because options expire today" } else { "" };
                format!("; a likely breach since {}{deposit}", clock(since))
            }
            State::Back { until, breach: None } => {
                format!("; it was over, and has to stay within until {}", clock(until))
            }
            State::Back { breach: Some(since), .. } => {
                format!("; within again after a likely breach at {}", clock(since))
            }
        };
        format!("{} of {} allowed{what}{}", self.title(), self.allowed(), self.doubt())
    }

    /// Before the day ends.
    pub fn too_much_to_keep(&self) -> String {
        format!("{}; only {} may be left at the end of the day{}", self.title(), self.allowed(), self.doubt())
    }

    pub fn at_the_end(&self) -> String {
        let allowed = self.allowed();
        format!("{} at the end of the day, {allowed} allowed: a likely breach{}", self.title(), self.doubt())
    }
}

fn clock(at: Timestamp) -> String {
    ist::from_utc(at).strftime("%H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn an_alert_says_until_when_there_is_time() {
        let at = |hour, minute| ist::at(date(2026, 12, 29), hour, minute);
        let net = Measured {
            index: "NIFTY",
            side: IndexSide::Net,
            value: dec!(53_100_000_000),
            limit: dec!(50_000_000_000),
            is_estimate: false,
            expires_today: false,
        };
        assert_eq!(
            net.during_the_day(State::Over { since: at(10, 2), until: at(10, 17) }),
            "NIFTY options, net: ₹5,310 crore of ₹5,000 crore allowed, since 10:02; still over at 10:17 it can count as a \
             breach"
        );
        let on_expiry = Measured { expires_today: true, is_estimate: true, ..net };
        assert_eq!(
            on_expiry.during_the_day(State::LikelyBreach { since: at(14, 50) }),
            "NIFTY options, net: ₹5,310 crore of ₹5,000 crore allowed; a likely breach since 14:50, which costs a deposit \
             because options expire today; an estimate, because the exchange has no volatility for the index"
        );
        let less = Measured { value: dec!(49_000_000_000), ..net };
        assert_eq!(less.near(), "NIFTY options, net: ₹4,900 crore, 98 % of the ₹5,000 crore allowed");
        assert_eq!(
            less.during_the_day(State::Back { until: at(10, 20), breach: None }),
            "NIFTY options, net: ₹4,900 crore of ₹5,000 crore allowed; it was over, and has to stay within until 10:20"
        );
        let end = Measured { side: IndexSide::Long, limit: dec!(15_000_000_000), ..net };
        assert_eq!(
            end.too_much_to_keep(),
            "NIFTY options, long side: ₹5,310 crore; only ₹1,500 crore may be left at the end of the day"
        );
        assert_eq!(
            end.at_the_end(),
            "NIFTY options, long side: ₹5,310 crore at the end of the day, ₹1,500 crore allowed: a likely breach"
        );
    }
}
