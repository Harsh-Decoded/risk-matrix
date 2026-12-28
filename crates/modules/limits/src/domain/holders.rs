//! Whose positions the exchanges count together: everybody under one tax number.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use reference::Snapshot;

/// A tax number stands once in the client list, with a client or with a broker account that several clients trade under.
#[derive(Debug, Clone, Default)]
pub struct Holders {
    /// Clients of a broker account, with the name that the account goes by.
    accounts: HashMap<String, Arc<str>>,
}

impl Holders {
    pub fn new(snapshot: &Snapshot) -> Self {
        // an account can have the code of a client who does not belong to it
        let own: HashSet<&str> =
            snapshot.clients.iter().filter(|c| c.broker_account.is_none()).map(|c| c.code.as_str()).collect();
        let mut names: HashMap<&str, Arc<str>> = HashMap::new();
        let mut accounts = HashMap::new();
        for client in &snapshot.clients {
            let Some(account) = client.broker_account.as_deref() else { continue };
            let name = names.entry(account).or_insert_with(|| {
                if own.contains(account) { format!("{account} (broker account)").into() } else { account.into() }
            });
            accounts.insert(client.code.clone(), Arc::clone(name));
        }
        Self { accounts }
    }

    /// The code of the client's broker account, or the client's own.
    pub fn of<'a>(&'a self, client: &'a Arc<str>) -> &'a Arc<str> {
        self.accounts.get(&**client).unwrap_or(client)
    }
}

#[cfg(test)]
mod tests {
    use reference::{Client, ClientStatus};

    use super::*;

    #[test]
    fn r17_the_clients_of_a_broker_account_count_as_one() {
        let client = |code: &str, account: Option<&str>| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: account.map(String::from),
            trade_ids: vec![],
        };
        let clients = vec![client("C1", Some("B1")), client("C2", Some("B1")), client("C3", None)];
        let holders = Holders::new(&Snapshot { clients, ..Snapshot::default() });
        let of = |code: &str| holders.of(&code.into()).to_string();
        assert_eq!([of("C1"), of("C2"), of("C3"), of("nobody")], ["B1", "B1", "C3", "nobody"]);

        let clients = vec![client("C1", Some("B1")), client("B1", None)];
        let holders = Holders::new(&Snapshot { clients, ..Snapshot::default() });
        assert_eq!(&**holders.of(&"C1".into()), "B1 (broker account)", "B1 is somebody else");
    }
}
