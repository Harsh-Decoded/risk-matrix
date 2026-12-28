//! A broker account: the exchange knows its clients as one, so what they hold against each other needs no margin.

use std::collections::BTreeMap;

use rust_decimal::Decimal;

use crate::domain::cross::CrossMargin;
use crate::domain::margin::Margin;

/// The quantities of an account's clients added up for each contract. What cancels out is gone.
pub fn netted(positions: impl IntoIterator<Item = (i64, i64)>) -> BTreeMap<i64, i64> {
    let mut out = BTreeMap::new();
    for (contract, quantity) in positions {
        *out.entry(contract).or_default() += quantity;
    }
    out.retain(|_, quantity| *quantity != 0);
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccountMargin {
    /// Of the netted positions.
    pub margin: Margin,
    /// What its clients need one by one.
    pub of_clients: Decimal,
    /// Nothing for an account that does not take part in cross margin.
    pub cross: CrossMargin,
    /// Whether all positions of all its clients are in it.
    pub has_all_positions: bool,
}

impl AccountMargin {
    pub fn is_complete(&self) -> bool {
        self.has_all_positions && self.margin.missing.is_empty()
    }

    /// What the exchange asks of the account.
    pub fn total(&self) -> Decimal {
        self.margin.total() - self.cross.saved
    }

    /// How much less the netted positions need than the clients one by one.
    pub fn saved_by_netting(&self) -> Decimal {
        self.of_clients - self.margin.total()
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::domain::basis::On;
    use crate::domain::made_up::*;
    use crate::domain::margin::margin;
    use kernel::Segment;

    #[test]
    fn r10_an_account_is_margined_on_what_its_clients_hold_together() {
        let mut day = Day::new(MONDAY);
        let future = day.future(Segment::NseFo, "ALPHA", JAN);
        let share = day.share("BETA", Some(dec!(20)));
        let basis = day.basis();
        let margin =
            |positions: &[(i64, i64)]| margin(&basis, On::Today, positions.iter().copied(), &SharePrice(dec!(1000)));
        let clients = [vec![(future, 300), (share, 10)], vec![(future, -200), (share, -10)]];

        let together = netted(clients.iter().flatten().copied());
        assert_eq!(together, BTreeMap::from([(future, 100)]));

        let of_clients = clients.iter().map(|c| margin(c).total()).sum();
        let account = AccountMargin { margin: margin(&[(future, 100)]), of_clients, ..Default::default() };
        // three and two hundred futures one by one, and one hundred together
        let one_hundred = margin(&[(future, 100)]).total();
        let shares = margin(&[(share, 10)]).total() * dec!(2);
        assert_eq!(account.saved_by_netting(), one_hundred * dec!(4) + shares);
    }
}
