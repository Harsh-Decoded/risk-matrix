//! Who holds what, in the finished form that other modules read. Nothing in it changes: a newer book takes its place.

use std::sync::Arc;

use rust_decimal::Decimal;

/// One contract of one client. Quantities are counted as the exchange counts them: shares on NSE and BSE, lots on MCX,
/// contracts in currency.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// The contract's permanent number.
    pub contract: i64,
    /// Brought into the day by the opening positions. Negative when sold.
    pub carried: i64,
    pub bought: i64,
    pub sold: i64,
    /// Price × quantity of today's trades, without the contract's multiplier.
    pub bought_value: Decimal,
    pub sold_value: Decimal,
}

impl Holding {
    pub fn net(&self) -> i64 {
        self.carried + self.bought - self.sold
    }

    pub(crate) fn is_empty(&self) -> bool {
        (self.carried, self.bought, self.sold) == (0, 0, 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientBook {
    /// The client's code. A pending client goes by the trade ID that nobody has claimed.
    pub client: Arc<str>,
    pub pending: bool,
    /// The number of the book in which this client last changed.
    pub version: u64,
    /// Rises when the past was corrected and not only added to: other opening positions, a trade that was taken back and
    /// that no other source has, or one that moved to another client. It counts from the start of the program.
    pub restated: u64,
    /// False when something of this client is known to be missing, such as a contract nobody recognised.
    pub complete: bool,
    /// Sorted by contract.
    pub holdings: Vec<Holding>,
}

impl ClientBook {
    /// Whatever its version is.
    pub(crate) fn says_the_same_as(&self, other: &Self) -> bool {
        (self.pending, self.restated, self.complete) == (other.pending, other.restated, other.complete)
            && self.holdings == other.holdings
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    /// The version of the day snapshot that the contracts come from.
    pub snapshot: i64,
    /// Rises with every change of a quantity, and of what is known to be missing.
    pub number: u64,
    /// The order systems whose trades cannot be read although their segment has opened. Nobody can say whose trades
    /// those are, so nobody's positions are certain while there is one.
    pub missing_sources: Vec<String>,
    /// Sorted by client.
    pub clients: Vec<Arc<ClientBook>>,
}

impl Book {
    /// A book by hand, for the tests of other modules.
    pub fn from_holdings(snapshot: i64, clients: impl IntoIterator<Item = (&'static str, Vec<Holding>)>) -> Self {
        let mut clients: Vec<_> = clients
            .into_iter()
            .map(|(client, mut holdings)| {
                holdings.sort_by_key(|h| h.contract);
                let client = client.into();
                Arc::new(ClientBook { client, pending: false, version: 1, restated: 0, complete: true, holdings })
            })
            .collect();
        clients.sort_by(|a, b| a.client.cmp(&b.client));
        Self { snapshot, number: 1, missing_sources: Vec::new(), clients }
    }

    pub fn client(&self, code: &str) -> Option<&Arc<ClientBook>> {
        self.clients.binary_search_by(|c| (*c.client).cmp(code)).ok().map(|at| &self.clients[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_made_by_hand_is_in_order_and_finds_its_clients() {
        let holding = |contract, carried| Holding { contract, carried, ..Holding::default() };
        let book = Book::from_holdings(7, [("C2", vec![holding(9, 5), holding(3, -2)]), ("C1", vec![])]);
        assert_eq!(book.clients.iter().map(|c| &*c.client).collect::<Vec<_>>(), ["C1", "C2"]);
        let second = book.client("C2").unwrap();
        assert_eq!(second.holdings.iter().map(|h| (h.contract, h.net())).collect::<Vec<_>>(), [(3, -2), (9, 5)]);
        assert!(book.client("C3").is_none());
    }
}
