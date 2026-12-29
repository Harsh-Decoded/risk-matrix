//! Amounts as people in India write them.

use rust_decimal::{Decimal, RoundingStrategy, dec};

/// Rupees.
pub const CRORE: Decimal = dec!(10_000_000);

/// `₹12,34,567`. Below zero with a minus in front.
pub fn rupees(amount: Decimal) -> String {
    let whole = amount.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    let sign = if whole.is_sign_negative() && !whole.is_zero() { "-" } else { "" };
    format!("{sign}₹{}", grouped(&whole.abs().normalize().to_string()))
}

/// `₹5,310.25 crore`. Rounded up when it is `over` a limit, so that it never reads as equal to it, and otherwise down.
pub fn crore(amount: Decimal, over: bool) -> String {
    let strategy = if over { RoundingStrategy::AwayFromZero } else { RoundingStrategy::ToZero };
    let crore = (amount / CRORE).round_dp_with_strategy(2, strategy).normalize();
    let text = crore.to_string();
    let (whole, places) = text.split_once('.').map_or((text.as_str(), String::new()), |(w, p)| (w, format!(".{p}")));
    format!("₹{}{places} crore", grouped(whole))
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

/// `1,20,000.75`, as exact as it is.
pub fn number(amount: Decimal) -> String {
    let text = amount.abs().normalize().to_string();
    let (whole, places) = text.split_once('.').unwrap_or((&text, ""));
    let (sign, point) = (if amount < Decimal::ZERO { "-" } else { "" }, if places.is_empty() { "" } else { "." });
    format!("{sign}{}{point}{places}", grouped(whole))
}

/// `once`, `3 times`
pub fn times(count: usize) -> String {
    if count == 1 { "once".into() } else { format!("{count} times") }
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
        let exact = [dec!(-250000.50), dec!(100), dec!(0.25)].map(number);
        assert_eq!(exact, ["-2,50,000.5", "100", "0.25"]);
    }

    #[test]
    fn a_large_amount_never_reads_as_equal_to_the_limit_it_breaks() {
        assert_eq!(crore(dec!(53_100_000_000), true), "₹5,310 crore");
        assert_eq!(crore(dec!(50_000_010_000), true), "₹5,000.01 crore");
        assert_eq!(crore(dec!(49_999_990_000), false), "₹4,999.99 crore");
        assert_eq!(crore(dec!(1_050_000_000_000), false), "₹1,05,000 crore");
        assert_eq!(crore(dec!(0), false), "₹0 crore");
    }

    #[test]
    fn a_share_is_never_shown_higher_than_it_is() {
        assert_eq!(percent(dec!(79.99)), "79.9 %");
        assert_eq!(percent(dec!(80.0)), "80 %");
    }
}
