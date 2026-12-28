//! Tells a correction of the past from something that only came on top.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rust_decimal::Decimal;
use trades::Side;

/// A trade as its client feels it. Another source has the same one under a number of its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Felt {
    pub client: Arc<str>,
    pub contract: i64,
    pub side: Side,
    pub quantity: i64,
    /// Price × quantity.
    pub value: Decimal,
}

/// The clients who hold something else because trades were taken back. A trade that comes from another source in the same
/// step changes nothing for its client.
pub fn corrected(gone: Vec<Felt>, new: Vec<Felt>) -> HashSet<Arc<str>> {
    if gone.is_empty() {
        return HashSet::new();
    }
    let mut left: HashMap<Felt, i64> = HashMap::new();
    gone.into_iter().for_each(|t| *left.entry(t).or_default() += 1);
    new.into_iter().for_each(|t| *left.entry(t).or_default() -= 1);
    // two sources can also split one trade in different ways
    let mut sums: HashMap<(Arc<str>, i64, Side), Change> = HashMap::new();
    for (trade, n) in left.into_iter().filter(|(_, n)| *n != 0) {
        let sum = sums.entry((trade.client, trade.contract, trade.side)).or_default();
        sum.is_less |= n > 0;
        sum.quantity += n * trade.quantity;
        sum.value += Decimal::from(n) * trade.value;
    }
    let is_real = |c: &Change| c.is_less && (c.quantity != 0 || !c.value.is_zero());
    sums.into_iter().filter(|(_, change)| is_real(change)).map(|((client, ..), _)| client).collect()
}

/// What one client lost in one contract and on one side, less what came instead.
#[derive(Default)]
struct Change {
    /// Whether anything was taken back at all.
    is_less: bool,
    quantity: i64,
    value: Decimal,
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    fn felt(client: &str, quantity: i64, price: Decimal) -> Felt {
        let value = price * Decimal::from(quantity);
        Felt { client: client.into(), contract: 1, side: Side::Buy, quantity, value }
    }

    fn clients(gone: Vec<Felt>, new: Vec<Felt>) -> Vec<String> {
        let mut out: Vec<String> = corrected(gone, new).iter().map(ToString::to_string).collect();
        out.sort();
        out
    }

    #[test]
    fn a_trade_that_only_comes_on_top_corrects_nothing() {
        assert!(clients(vec![], vec![felt("C1", 5, dec!(100))]).is_empty());
    }

    #[test]
    fn a_trade_that_another_source_still_has_corrects_nothing() {
        let (same, later) = (felt("C1", 10, dec!(100)), felt("C1", 3, dec!(101)));
        assert!(clients(vec![same.clone()], vec![same.clone(), later]).is_empty());
        assert!(clients(vec![same], vec![felt("C1", 5, dec!(100)), felt("C1", 5, dec!(100.0))]).is_empty());
    }

    #[test]
    fn a_trade_that_is_gone_or_different_corrects_its_client() {
        let (one, other) = (felt("C1", 10, dec!(100)), felt("C2", 10, dec!(100)));
        assert_eq!(clients(vec![one.clone()], vec![]), ["C1"]);
        assert_eq!(clients(vec![one.clone(), one.clone()], vec![one.clone()]), ["C1"], "one of two is gone");
        assert_eq!(clients(vec![one.clone()], vec![felt("C1", 9, dec!(100))]), ["C1"]);
        assert_eq!(clients(vec![one.clone()], vec![felt("C1", 10, dec!(99))]), ["C1"]);
        assert_eq!(clients(vec![one], vec![other]), ["C1"], "it is another client's now");
    }
}
