//! When a figure is worth an alert, as the desk writes it: `> 80`, `>= 10 and < 20`, `< -50000 or > 50000`.

use std::fmt;
use std::str::FromStr;

use reference::files::table::decimal;
use rust_decimal::{Decimal, dec};

use crate::domain::limit_line::LARGEST;

/// Figures are rounded to this before they are compared.
pub const PLACES: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    LessOrEqual,
    MoreOrEqual,
    Less,
    More,
    Equal,
}

impl Sign {
    /// The longer ones first, because the shorter ones begin like them.
    const ALL: [Self; 5] = [Self::LessOrEqual, Self::MoreOrEqual, Self::Less, Self::More, Self::Equal];

    fn text(self) -> &'static str {
        match self {
            Self::LessOrEqual => "<=",
            Self::MoreOrEqual => ">=",
            Self::Less => "<",
            Self::More => ">",
            Self::Equal => "=",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Comparison {
    sign: Sign,
    than: Decimal,
}

impl Comparison {
    fn holds(&self, figure: Decimal) -> bool {
        match self.sign {
            Sign::LessOrEqual => figure <= self.than,
            Sign::MoreOrEqual => figure >= self.than,
            Sign::Less => figure < self.than,
            Sign::More => figure > self.than,
            Sign::Equal => figure == self.than,
        }
    }
}

/// It holds when all comparisons of one group do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition(Vec<Vec<Comparison>>);

impl Condition {
    pub fn holds(&self, figure: Decimal) -> bool {
        self.0.iter().any(|group| group.iter().all(|c| c.holds(figure)))
    }

    /// With every number written by `number`.
    pub fn in_words(&self, number: impl Fn(Decimal) -> String) -> String {
        let one = |c: &Comparison| format!("{} {}", c.sign.text(), number(c.than));
        let group = |group: &Vec<Comparison>| group.iter().map(one).collect::<Vec<_>>().join(" and ");
        self.0.iter().map(group).collect::<Vec<_>>().join(" or ")
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.in_words(|than| than.to_string()))
    }
}

impl FromStr for Condition {
    /// For the desk.
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        let groups = text.split(" or ").map(|group| {
            let comparisons = group.split(" and ").map(comparison).collect::<Result<Vec<_>, _>>()?;
            if can_hold(&comparisons) { Ok(comparisons) } else { Err(format!("nothing can be {group}")) }
        });
        Ok(Self(groups.collect::<Result<_, _>>()?))
    }
}

fn comparison(text: &str) -> Result<Comparison, String> {
    let found = Sign::ALL.into_iter().find_map(|sign| Some((sign, text.trim().strip_prefix(sign.text())?)));
    let Some((sign, number)) = found else {
        return Err("write it like > 80, or >= 10 and < 20, or < -5 or > 5".into());
    };
    let number = number.trim();
    match decimal(&without_groups(number)) {
        None => Err(format!("{number:?} is not a number")),
        Some(than) if than.abs() > LARGEST => Err(format!("{number} is too large")),
        Some(than) if than.normalize().scale() > PLACES => {
            Err(format!("{number} has more than {PLACES} decimal places"))
        }
        Some(than) => Ok(Comparison { sign, than: than.normalize() }),
    }
}

/// `5,00,000` and `500,000` as `500000`. A comma that stands elsewhere stays, and then it is no number: in `5,00,00` a
/// digit is missing, and `1,50` is meant as one and a half.
fn without_groups(number: &str) -> String {
    let whole = number.split('.').next().unwrap_or_default().trim_start_matches(['-', '+']);
    let sizes: Vec<usize> = whole.split(',').map(str::len).collect();
    let is_grouped = match &sizes[..] {
        [first, between @ .., 3] => [2, 3].iter().any(|n| (1..=*n).contains(first) && between.iter().all(|b| b == n)),
        _ => false,
    };
    if is_grouped { number.replace(',', "") } else { number.to_string() }
}

/// A group that holds anywhere holds at one of its numbers or right beside one.
fn can_hold(group: &[Comparison]) -> bool {
    const STEP: Decimal = dec!(0.01);
    let beside = group.iter().flat_map(|c| [c.than - STEP, c.than, c.than + STEP]);
    beside.into_iter().any(|figure| group.iter().all(|c| c.holds(figure)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r28_a_condition_holds_when_all_parts_of_one_side_do() {
        let holds = |text: &str| {
            let condition: Condition = text.parse().unwrap();
            [dec!(-60), dec!(10), dec!(15), dec!(20), dec!(80.01)].map(|figure| condition.holds(figure))
        };
        assert_eq!(holds("> 80"), [false, false, false, false, true]);
        assert_eq!(holds(">= 10 and < 20"), [false, true, true, false, false]);
        assert_eq!(holds("< -50 or > 50"), [true, false, false, false, true]);
        assert_eq!(holds("=15 OR >10 AND <=20"), [false, false, true, true, false]);
    }

    #[test]
    fn it_is_kept_as_it_reads_back() {
        for (text, kept) in [
            ("  >80", "> 80"),
            (">=10  AND <20.50", ">= 10 and < 20.5"),
            ("<-50 or >5,00,000", "< -50 or > 500000"),
            ("= 0", "= 0"),
            ("> 12,34,567.5", "> 1234567.5"),
            ("< -1,234,567 or > 1,000", "< -1234567 or > 1000"),
        ] {
            let condition: Condition = text.parse().unwrap();
            assert_eq!(condition.to_string(), kept);
            assert_eq!(kept.parse(), Ok(condition));
        }
    }

    #[test]
    fn e2_what_cannot_be_meant_is_refused_with_the_reason() {
        for (text, reason) in [
            ("", "write it like"),
            ("80", "write it like"),
            ("> ten", "\"ten\" is not a number"),
            ("> 1,5", "\"1,5\" is not a number"),
            ("> 1,50", "\"1,50\" is not a number"),
            ("< -5,00,00", "\"-5,00,00\" is not a number"),
            ("> 1,234,56", "is not a number"),
            ("> 1,23,4567", "is not a number"),
            ("> 1234,567", "is not a number"),
            ("> ,500", "is not a number"),
            ("> 5 or", "\"5 or\" is not a number"),
            ("> 1.234", "more than 2 decimal places"),
            ("> 1E20", "too large"),
            ("> 5 and < 5.01", "nothing can be > 5 and < 5.01"),
            ("< -5 and > 5", "nothing can be"),
        ] {
            let problem = text.parse::<Condition>().unwrap_err();
            assert!(problem.contains(reason), "{text}: {problem}");
        }
    }
}
