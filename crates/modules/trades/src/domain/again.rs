//! Compares a file that was written again with what was read from it before.

use std::collections::HashMap;

use crate::domain::line::Reported;

/// A trade of the file as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Before {
    pub id: i64,
    pub line: i64,
    pub counts: bool,
    pub reported: Reported,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Difference {
    /// Trades that are still there, on another line: their id and the line.
    pub moved: Vec<(i64, i64)>,
    /// Trades that are no longer there.
    pub gone: Vec<i64>,
    /// Places in the new list.
    pub new: Vec<usize>,
}

/// A trade is the same when everything the file says of it is the same. So a file that only has other lines around its
/// trades changes nothing.
pub fn difference(mut before: Vec<Before>, now: &[(i64, Reported)]) -> Difference {
    // of two equal ones, the one that counts stays
    before.sort_by_key(|b| (!b.counts, b.id));
    let mut waiting: HashMap<&Reported, Vec<usize>> = HashMap::new();
    for (at, (_, reported)) in now.iter().enumerate().rev() {
        waiting.entry(reported).or_default().push(at);
    }
    let mut out = Difference::default();
    let mut is_new = vec![true; now.len()];
    for b in &before {
        match waiting.get_mut(&b.reported).and_then(Vec::pop) {
            Some(at) => {
                is_new[at] = false;
                if now[at].0 != b.line {
                    out.moved.push((b.id, now[at].0));
                }
            }
            None => out.gone.push(b.id),
        }
    }
    out.new = (0..now.len()).filter(|at| is_new[*at]).collect();
    out
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::*;
    use crate::domain::trade::Side;

    fn trade(trade_id: &str, quantity: i64) -> Reported {
        Reported {
            contract: 1,
            trade_number: None,
            trade_id: trade_id.into(),
            side: Side::Buy,
            quantity,
            price: Decimal::ONE_HUNDRED,
            at: None,
        }
    }

    fn before(id: i64, counts: bool, reported: Reported) -> Before {
        Before { id, line: id, counts, reported }
    }

    #[test]
    fn t5_only_what_really_changed_is_new_or_gone() {
        let old = vec![before(1, true, trade("A", 5)), before(2, true, trade("B", 5)), before(3, true, trade("C", 5))];
        let now = [(1, trade("A", 5)), (2, trade("B", 7)), (4, trade("C", 5))];
        let expected = Difference { moved: vec![(3, 4)], gone: vec![2], new: vec![1] };
        assert_eq!(difference(old, &now), expected);
    }

    #[test]
    fn t5_two_equal_lines_are_two_trades_and_the_one_that_counts_stays() {
        let old = || vec![before(1, false, trade("A", 5)), before(2, true, trade("A", 5))];
        let same = difference(old(), &[(1, trade("A", 5)), (2, trade("A", 5))]);
        assert_eq!((same.gone, same.new), (vec![], vec![]));
        assert_eq!(difference(old(), &[(2, trade("A", 5))]).gone, [1]);
        let three = [(1, trade("A", 5)), (2, trade("A", 5)), (3, trade("A", 5))];
        assert_eq!(difference(old(), &three).new, [2]);
    }
}
