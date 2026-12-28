//! BSE's clearing corporation says what may offset what in cross margin: `IW_DDMMYY` with the shares of each index, and
//! `IB_DDMMYY` with pairs of indices. The last line of both has totals, so a file that was cut off is noticed.

use jiff::civil::Date;
use reference::files::table::decimal;
use reference::files::{FileProblem, Lines};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::domain::cross::{BasketLine, PairLine};

fn unreadable<T>(problem: String) -> Result<T, FileProblem> {
    Err(FileProblem::Unreadable(problem))
}

/// The day the file is of, and the shares of the indices.
pub fn baskets(bytes: &[u8]) -> Result<(Date, Lines<BasketLine>), FileProblem> {
    read(bytes, &[3], |fields| {
        let [index, lot, share, quantity] = fields else { return None };
        let (lot, quantity) = (whole_lot(lot)?, above_zero(quantity)?);
        Some(BasketLine { index: code(index)?, lot, share: code(share)?, quantity })
    })
}

/// The day the file is of, and the pairs of indices.
pub fn pairs(bytes: &[u8]) -> Result<(Date, Lines<PairLine>), FileProblem> {
    read(bytes, &[4, 5], |fields| {
        let [first, lot, second, ratio, same, other] = fields else { return None };
        Some(PairLine {
            first: code(first)?,
            first_lot: whole_lot(lot)?,
            second: code(second)?,
            ratio: above_zero(ratio)?,
            benefit_same_expiry: percent(same)?,
            benefit_other_expiry: percent(other)?,
        })
    })
}

fn code(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_uppercase())
}

fn above_zero(text: &str) -> Option<Decimal> {
    decimal(text).filter(|d| *d > Decimal::ZERO)
}

fn whole_lot(text: &str) -> Option<i64> {
    above_zero(text).filter(Decimal::is_integer)?.to_i64()
}

fn percent(text: &str) -> Option<Decimal> {
    decimal(text).filter(|p| *p >= Decimal::ZERO && *p <= Decimal::ONE_HUNDRED)
}

/// `summed` are the columns whose sums stand in the last line after the number of lines, counted from 0. One line that
/// cannot be read spoils the whole file: an index with a share missing would offset too much.
fn read<T>(
    bytes: &[u8],
    summed: &[usize],
    line: impl Fn(&[&str]) -> Option<T>,
) -> Result<(Date, Lines<T>), FileProblem> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = (1..).zip(text.lines().map(str::trim)).filter(|(_, l)| !l.is_empty());
    let (_, heading) = lines.next().ok_or(FileProblem::Empty)?;
    let date = heading.strip_prefix('#').and_then(|h| h.split('|').next());
    let Some(date) = date.and_then(|d| Date::strptime("%d-%m-%Y", d.trim()).ok()) else {
        return unreadable("its first line has no date".into());
    };
    let mut out = Lines::default();
    let mut found = vec![Decimal::ZERO; summed.len() + 1];
    for (number, content) in lines {
        if let Some(totals) = content.strip_prefix("##") {
            let totals: Vec<Option<Decimal>> = totals.split(['|', ',']).map(|t| decimal(t.trim())).collect();
            let agree = found.iter().enumerate().all(|(at, sum)| totals.get(at) == Some(&Some(*sum)));
            return if agree {
                Ok((date, out))
            } else {
                unreadable("the totals in its last line are not those of its lines".into())
            };
        }
        let fields: Vec<&str> = content.split(',').map(str::trim).collect();
        let Some(item) = line(&fields) else { return unreadable(format!("line {number} is not as expected")) };
        out.add(number, Ok(item));
        found[0] += Decimal::ONE;
        for (sum, column) in found[1..].iter_mut().zip(summed) {
            *sum += decimal(fields[*column]).unwrap_or_default();
        }
    }
    unreadable("its last line with the totals is missing".into())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    const DAY: Date = date(2027, 1, 4);

    #[test]
    fn r11_the_shares_of_an_index_are_read() {
        let text = b"#04-01-2027|IW_040127|\nIDX,25,ALPH,56.3604\nIDX,25,BETA,10\n##2|66.3604\n";
        let (day, lines) = baskets(text).unwrap();
        let alpha = BasketLine { index: "IDX".into(), lot: 25, share: "ALPH".into(), quantity: dec!(56.3604) };
        assert_eq!((day, &lines.good[0], lines.good.len()), (DAY, &alpha, 2));
    }

    #[test]
    fn r11_the_pairs_of_indices_are_read() {
        let (day, lines) = pairs(b"#04-01-2027|IB_040127|\r\nIDX,65,OTH,0.38,70,60\r\n##1|70,60\r\n").unwrap();
        let pair = PairLine {
            first: "IDX".into(),
            first_lot: 65,
            second: "OTH".into(),
            ratio: dec!(0.38),
            benefit_same_expiry: dec!(70),
            benefit_other_expiry: dec!(60),
        };
        assert_eq!((day, lines.good), (DAY, vec![pair]));
    }

    #[test]
    fn e2_a_file_that_was_cut_off_or_changed_is_refused() {
        for (text, problem) in [
            ("#04-01-2027|IW|\nIDX,25,ALPH,56\n##2|66", "the totals"),
            ("#04-01-2027|IW|\nIDX,25,ALPH,57\n##1|56", "the totals"),
            ("#04-01-2027|IW|\nIDX,25,ALPH,57\n##1", "the totals"),
            ("#04-01-2027|IW|\nIDX,25,ALPH,57\n", "its last line"),
            ("#04-01-2027|IW|\nIDX,0,ALPH,57\n##1|57", "line 2"),
            ("#04-01-2027|IW|\nIDX,25,ALPH\n##1|57", "line 2"),
            ("IDX,25,ALPH,57\n##1|57", "its first line"),
        ] {
            let refused = baskets(text.as_bytes()).unwrap_err().to_string();
            assert!(refused.contains(problem), "{text}: {refused}");
        }
        assert!(matches!(baskets(b"\n"), Err(FileProblem::Empty)));
    }
}
