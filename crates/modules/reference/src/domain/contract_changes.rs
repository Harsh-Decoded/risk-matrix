//! Follows futures and options over the days on which the exchange turned them into others.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::domain::company_action::Ratio;
use crate::domain::overnight::Change;

/// What a contract has become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub contract: i64,
    pub ratio: Ratio,
    /// Taken off the price at which quantity 1 of before was bought. Only a future has it.
    pub lowered: Decimal,
}

/// By the day from which on they hold. One number can stand for another option after such a day, so a contract can
/// only be followed from a day on.
#[derive(Debug, Clone, Default)]
pub struct ContractChanges(BTreeMap<Date, HashMap<i64, Change>>);

impl FromIterator<(Date, Change)> for ContractChanges {
    fn from_iter<T: IntoIterator<Item = (Date, Change)>>(changes: T) -> Self {
        let mut out = Self::default();
        for (day, change) in changes {
            out.0.entry(day).or_default().insert(change.contract, change);
        }
        out
    }
}

impl ContractChanges {
    /// What the contract that was held at the end of `day` is now. `None` when nothing happened to it.
    pub fn since(&self, day: Date, contract: i64) -> Option<Now> {
        let mut now = Now { contract, ratio: Ratio::ONE, lowered: Decimal::ZERO };
        let mut has_changed = false;
        for (_, changes) in self.0.iter().filter(|(from, _)| **from > day) {
            if let Some(change) = changes.get(&now.contract) {
                now = Now {
                    contract: change.became,
                    lowered: now.lowered + change.lowered * now.ratio.after / now.ratio.before,
                    ratio: now.ratio.times(change.ratio()),
                };
                has_changed = true;
            }
        }
        has_changed.then_some(now)
    }

    /// The same for a name that somebody still uses. It means the contract that had the name last.
    pub fn of_former(&self, contract: i64) -> Option<Now> {
        let (day, _) = self.0.iter().rev().find(|(_, changes)| changes.contains_key(&contract))?;
        self.since(day.yesterday().ok()?, contract)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    const MONDAY: Date = date(2026, 12, 21);
    const FRIDAY: Date = date(2026, 12, 25);

    fn change(contract: i64, became: i64, lots: (i64, i64), lowered: Decimal) -> Change {
        Change { contract, became, lot_before: lots.0, lot_after: lots.1, lowered }
    }

    #[test]
    fn a_contract_is_followed_over_several_changes() {
        let all: ContractChanges =
            [(MONDAY, change(1, 2, (100, 500), dec!(0))), (FRIDAY, change(2, 3, (1, 1), dec!(4)))]
                .into_iter()
                .collect();
        let now = all.since(date(2026, 12, 18), 1).unwrap();
        assert_eq!((now.contract, now.ratio.quantity(100), now.lowered), (3, 500, dec!(20)));
        let now = all.since(MONDAY, 2).unwrap();
        assert_eq!((now.contract, now.ratio.quantity(100), now.lowered), (3, 100, dec!(4)));
        assert_eq!((all.since(MONDAY, 1), all.since(FRIDAY, 2)), (None, None));
    }

    #[test]
    fn r23_a_name_that_went_on_to_another_option_means_the_one_that_had_it_last() {
        let all: ContractChanges = [
            (MONDAY, change(1, 2, (1, 1), dec!(10))),
            (FRIDAY, change(1, 4, (1, 1), dec!(10))),
            (FRIDAY, change(2, 5, (1, 1), dec!(10))),
        ]
        .into_iter()
        .collect();
        assert_eq!(all.of_former(1).map(|n| n.contract), Some(4));
        assert_eq!(all.of_former(3), None);
    }
}
