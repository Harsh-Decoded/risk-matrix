//! Amounts as people in India write them.

use rust_decimal::{Decimal, RoundingStrategy};

/// `₹12,34,567`. Below zero with a minus in front.
pub fn rupees(amount: Decimal) -> String {
    let whole = amount.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    let sign = if whole.is_sign_negative() && !whole.is_zero() { "-" } else { "" };
    format!("{sign}₹{}", grouped(&whole.abs().normalize().to_string()))
}

/// `1,20,000`
pub fn quantity(count: i64) -> String {
    let sign = if count < 0 { "-" } else { "" };
    format!("{sign}{}", grouped(&count.unsigned_abs().to_string()))
}

/// A quantity that may have a fraction, without it.
pub fn whole(count: Decimal) -> String {
    quantity(i64::try_from(count.trunc()).unwrap_or(i64::MAX))
}

/// `12.5 %`. Rounded down, so that nobody reads a limit as broken by a figure that seems to equal it.
pub fn percent(share: Decimal) -> String {
    format!("{} %", share.round_dp_with_strategy(1, RoundingStrategy::ToZero).normalize())
}

/// The last three digits, and pairs before them.
fn grouped(digits: &str) -> String {
    let Some(at) = digits.len().checked_sub(3).filter(|at| *at > 0) else { return digits.to_string() };
    let (front, last) = digits.split_at(at);
    let mut out = String::with_capacity(digits.len() * 2);
    for (n, digit) in front.chars().enumerate() {
        if n > 0 && (front.len() - n).is_multiple_of(2) {
            out.push(',');
        }
        out.push(digit);
    }
    format!("{out},{last}")
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn amounts_are_grouped_in_lakhs_and_crores() {
        for (amount, text) in [
            (dec!(0), "₹0"),
            (dec!(999.4), "₹999"),
            (dec!(-1000), "-₹1,000"),
            (dec!(99999.5), "₹1,00,000"),
            (dec!(1234567), "₹12,34,567"),
            (dec!(15000000000), "₹15,00,00,00,000"),
            (dec!(-0.2), "₹0"),
        ] {
            assert_eq!(rupees(amount), text);
        }
        assert_eq!((quantity(-120_000).as_str(), quantity(75).as_str()), ("-1,20,000", "75"));
    }

    #[test]
    fn a_share_is_never_shown_higher_than_it_is() {
        assert_eq!(percent(dec!(79.99)), "79.9 %");
        assert_eq!(percent(dec!(80.0)), "80 %");
    }
}
