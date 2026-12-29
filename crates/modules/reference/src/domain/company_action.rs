//! What a company does with its shares, read from the text of the exchange's list.

use std::fmt;

use jiff::civil::Date;
use rust_decimal::{Decimal, RoundingStrategy};

/// So many shares after a change for so many before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    pub after: Decimal,
    pub before: Decimal,
}

impl Ratio {
    pub const ONE: Self = Self { after: Decimal::ONE, before: Decimal::ONE };

    /// `None` when one of the two is not above zero.
    pub fn new(after: Decimal, before: Decimal) -> Option<Self> {
        (after > Decimal::ZERO && before > Decimal::ZERO).then_some(Self { after, before })
    }

    pub fn is_one(self) -> bool {
        self.after == self.before
    }

    /// A part of a share is paid out in money and never booked.
    pub fn quantity(self, held: i64) -> i64 {
        let now = Decimal::from(held) * self.after / self.before;
        i64::try_from(now.round_dp(6).round_dp_with_strategy(0, RoundingStrategy::ToZero)).unwrap_or(held)
    }

    pub fn price(self, before: Decimal) -> Decimal {
        before * self.before / self.after
    }

    pub fn times(self, other: Self) -> Self {
        Self { after: self.after * other.after, before: self.before * other.before }
    }
}

/// Whoever has `held` shares may buy `new` more at `price`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    pub new: Decimal,
    pub held: Decimal,
    pub price: Decimal,
}

impl Rights {
    /// What a share is worth without the right. A right to buy above the price is worth nothing.
    fn price(self, before: Decimal) -> Decimal {
        if self.price >= before {
            return before;
        }
        (before * self.held + self.price * self.new) / (self.held + self.new)
    }
}

/// One line of the exchange's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyAction {
    /// The first day on which the share trades without it.
    pub ex_date: Date,
    /// As NSE calls the share.
    pub symbol: String,
    pub purpose: String,
    pub face_value: Option<Decimal>,
}

/// What an action does to a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meaning {
    pub shares: Ratio,
    pub rights: Option<Rights>,
    /// For each share, as far as the text says it.
    pub dividend: Decimal,
    /// It changes the share, and only a person can say how.
    pub is_unclear: bool,
}

impl Meaning {
    /// Whether anything of it is worth keeping. Meetings and interest are not.
    pub fn matters(&self) -> bool {
        self.changes_share() || self.dividend > Decimal::ZERO
    }

    pub fn changes_share(&self) -> bool {
        !self.shares.is_one() || self.rights.is_some() || self.is_unclear
    }

    /// What a price from before the ex-date is on it. Exchanges leave the closing price as it is for a dividend.
    pub fn price(&self, before: Decimal) -> Decimal {
        let price = self.shares.price(before);
        self.rights.map_or(price, |r| r.price(price)).round_dp(6)
    }
}

/// In words, for a person who compares it with the text of the list.
impl fmt::Display for Meaning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if !self.shares.is_one() {
            parts.push(format!("{} shares for {}", self.shares.after.normalize(), self.shares.before.normalize()));
        }
        if let Some(Rights { new, held, price }) = self.rights {
            let [new, held, price] = [new, held, price].map(|n| n.normalize());
            parts.push(format!("{new} new for {held} held, to buy at {price}"));
        }
        if !self.dividend.is_zero() {
            parts.push(format!("a dividend of {}", self.dividend.normalize()));
        }
        if self.is_unclear {
            parts.push("something that only a person can say".into());
        }
        f.write_str(&parts.join(", "))
    }
}

impl CompanyAction {
    /// One text can name several things, such as `Bonus 1:1/Dividend - Rs 5 Per Share`.
    pub fn meaning(&self) -> Meaning {
        let mut out = Meaning { shares: Ratio::ONE, rights: None, dividend: Decimal::ZERO, is_unclear: false };
        let text = self.purpose.to_uppercase().replace("/-", " ").replace("SUB DIVISION", "SUB-DIVISION");
        for part in text.split(['/', '&']).flat_map(|p| p.split(" AND ")) {
            let has = |words: &[&str]| words.iter().any(|w| part.contains(w));
            if has(&["DEMERGER", "ARRANGEMENT", "AMALGAMATION", "MERGER", "REDUCTION", "SPIN"]) {
                out.is_unclear = true;
            } else if has(&["SPLIT", "SUB-DIVISION", "CONSOLIDATION"]) {
                match split(part) {
                    Some(ratio) => out.shares = out.shares.times(ratio),
                    None => out.is_unclear = true,
                }
            } else if has(&["BONUS"]) {
                match bonus(part) {
                    Some(ratio) => out.shares = out.shares.times(ratio),
                    None => out.is_unclear = true,
                }
            } else if part.split_whitespace().any(|w| matches!(w, "RIGHTS" | "RIGHT")) {
                match rights(part, self.face_value).filter(|_| out.rights.is_none()) {
                    Some(rights) => out.rights = Some(rights),
                    None => out.is_unclear = true,
                }
            } else if has(&["DIVIDEND"]) {
                out.dividend += rupees_after(part, "").unwrap_or_default();
            }
        }
        out
    }
}

/// `FACE VALUE SPLIT (SUB-DIVISION) - FROM RS 10 PER SHARE TO RS 2 PER SHARE`: the face value falls, the shares grow.
fn split(part: &str) -> Option<Ratio> {
    Ratio::new(rupees_after(part, "FROM")?, rupees_after(part, "TO")?)
}

/// `BONUS 1:2`: one new share for two held. A bonus of anything but shares, such as debentures, has a word between.
fn bonus(part: &str) -> Option<Ratio> {
    const OF_SHARES: [&str; 11] = ["ISSUE", "EQUITY", "SHARE", "SHARES", "OF", "IN", "THE", "RATIO", "-", "BONUS", ":"];
    let after = &part[part.find("BONUS")?..];
    let ratio = after.split_whitespace().find(|w| !OF_SHARES.contains(w))?;
    let (new, held) = in_ratio(ratio)?;
    Ratio::new(new + held, held)
}

/// `RIGHTS 2:21 @ PREMIUM RS 748`: two new shares for 21 held, each at the premium on top of the face value. An amount
/// that is not called a premium could be the whole price.
fn rights(part: &str, face_value: Option<Decimal>) -> Option<Rights> {
    let (new, held) = part.split_whitespace().find_map(in_ratio)?;
    let premium = if part.contains("PREMIUM") {
        rupees_after(part, "PREMIUM")?
    } else if part.split_whitespace().any(|w| w == "PAR") || rupees_after(part, "").is_none() {
        Decimal::ZERO
    } else {
        return None;
    };
    Some(Rights { new, held, price: premium + face_value? })
}

/// `2:21`
fn in_ratio(word: &str) -> Option<(Decimal, Decimal)> {
    let (a, b) = word.split_once(':')?;
    let above_zero = |text| number(text).filter(|n| *n > Decimal::ZERO);
    above_zero(a).zip(above_zero(b))
}

/// The first amount after `word`: `RS 10`, `RS. 10`, `RS.10` and `RE 1` all come.
fn rupees_after(part: &str, word: &str) -> Option<Decimal> {
    let words: Vec<&str> = part.split(|c: char| c.is_whitespace() || c == '-').filter(|w| !w.is_empty()).collect();
    let from = if word.is_empty() { 0 } else { words.iter().position(|w| *w == word)? };
    let of = &words[from..];
    of.iter().enumerate().find_map(|(at, w)| {
        let glued = w.strip_prefix("RS").or_else(|| w.strip_prefix("RE"))?.trim_start_matches('.');
        number(if glued.is_empty() { of.get(at + 1)? } else { glued })
    })
}

fn number(text: &str) -> Option<Decimal> {
    text.replace(',', "").trim_end_matches('.').parse().ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    fn meaning(purpose: &str) -> Meaning {
        let (ex_date, face_value) = (date(2026, 12, 29), Some(dec!(2)));
        CompanyAction { ex_date, symbol: "ACME".into(), purpose: purpose.into(), face_value }.meaning()
    }

    fn shares(purpose: &str) -> (Decimal, Decimal) {
        let m = meaning(purpose);
        assert!(!m.is_unclear, "{purpose}");
        (m.shares.after, m.shares.before)
    }

    #[test]
    fn r22_bonus_and_split_say_how_many_shares_come_of_one() {
        assert_eq!(shares("Bonus 1:1"), (dec!(2), dec!(1)));
        assert_eq!(shares("BONUS 3:2"), (dec!(5), dec!(2)));
        assert_eq!(shares("Bonus Issue Of Equity Shares In The Ratio 1:4"), (dec!(5), dec!(4)));
        assert_eq!(
            shares("Face Value Split (Sub-Division) - From Rs 10/- Per Share To Rs 2/- Per Share"),
            (dec!(10), dec!(2))
        );
        assert_eq!(
            shares("Face Value Split (Sub-Division) - From Re 1/- Per Share To Re 0.50/- Per Share"),
            (dec!(1), dec!(0.50))
        );
        assert_eq!(shares("Consolidation Of Shares From Rs.1 To Rs.10"), (dec!(1), dec!(10)));
        let both = "Bonus 1:1/Face Value Split (Sub-Division) - From Rs 10/- Per Share To Rs 5/- Per Share";
        assert_eq!(shares(both), (dec!(20), dec!(5)));
    }

    #[test]
    fn a_right_lowers_the_price_and_leaves_the_shares() {
        let m = meaning("Rights 2:21 @ Premium Rs 748/-");
        assert_eq!((m.shares, m.rights.map(|r| r.price)), (Ratio::ONE, Some(dec!(750))));
        assert_eq!(m.price(dec!(1000)), dec!(978.260870));
        assert_eq!(m.price(dec!(700)), dec!(700), "nobody buys above the price");
        assert_eq!(meaning("Rights 1:4 @ Par").rights.map(|r| r.price), Some(dec!(2)));
        assert_eq!(meaning("Rights 1:4 @ Premium Rs 1,249/-").rights.map(|r| r.price), Some(dec!(1251)));
        assert_eq!(meaning("Right 1:15 @ Premium Rs 98/-").rights.map(|r| r.price), Some(dec!(100)));
        assert_eq!(meaning("Rights 1:4 @ Par Rs 2/-").rights.map(|r| r.price), Some(dec!(2)));
    }

    #[test]
    fn a_dividend_changes_no_share_and_a_meeting_does_not_matter() {
        let m = meaning("Interim Dividend - Rs 10.25 Per Share/Special Dividend - Re 1 Per Share");
        assert_eq!((m.dividend, m.changes_share(), m.matters()), (dec!(11.25), false, true));
        assert_eq!(m.price(dec!(400)), dec!(400));
        for nothing in ["Annual General Meeting", "Interest Payment", "Buy Back", "Redemption"] {
            assert!(!meaning(nothing).matters(), "{nothing}");
        }
        assert_eq!(meaning("Annual General Meeting/Dividend - Rs 5 Per Share").dividend, dec!(5));
    }

    #[test]
    fn what_nobody_can_work_out_is_named_as_unclear() {
        for purpose in [
            "Demerger",
            "Scheme Of Arrangement - Bonus Ncrps 46:1",
            "Bonus Debentures 1:1",
            "Bonus",
            "Face Value Split (Sub-Division)",
            "Rights",
            "Rights 1:4 @ Rs 120/-",
            "Capital Reduction",
            "Amalgamation",
        ] {
            let m = meaning(purpose);
            assert!(m.is_unclear && m.matters() && m.shares.is_one(), "{purpose}");
        }
    }

    #[test]
    fn r22_the_value_stays_and_a_part_of_a_share_is_not_booked() {
        let ratio = Ratio::new(dec!(5), dec!(4)).unwrap();
        assert_eq!((ratio.quantity(400), ratio.price(dec!(1000))), (500, dec!(800)));
        assert_eq!((ratio.quantity(7), ratio.quantity(-7)), (8, -8));
        let third = Ratio::new(dec!(4), dec!(3)).unwrap();
        assert_eq!(third.quantity(300), 400);
        assert_eq!(Ratio::new(dec!(0), dec!(1)), None);
    }
}
