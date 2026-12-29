//! Whose positions the exchanges count together: everybody under one tax number.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use reference::Snapshot;

use crate::domain::limit::Scope;

struct Account {
    code: String,
    /// What the account goes by.
    name: Arc<str>,
}

/// A tax number stands once in the client list, with a client or with a broker account that several clients trade under.
#[derive(Default)]
pub struct Holders {
    /// Of the clients who trade under one.
    accounts: HashMap<String, Arc<Account>>,
    /// The codes of the accounts by what they go by.
    codes: HashMap<Arc<str>, String>,
}

impl Holders {
    pub fn new(snapshot: &Snapshot) -> Self {
        // an account can have the code of a client who does not belong to it
        let own: HashSet<&str> =
            snapshot.clients.iter().filter(|c| c.broker_account.is_none()).map(|c| c.code.as_str()).collect();
        let mut by_code: HashMap<&str, Arc<Account>> = HashMap::new();
        let mut accounts = HashMap::new();
        for client in &snapshot.clients {
            let Some(code) = client.broker_account.as_deref() else { continue };
            let account = by_code.entry(code).or_insert_with(|| {
                let name = if own.contains(code) { format!("{code} (broker account)").into() } else { code.into() };
                Arc::new(Account { code: code.into(), name })
            });
            accounts.insert(client.code.clone(), Arc::clone(account));
        }
        let codes = by_code.values().map(|a| (Arc::clone(&a.name), a.code.clone())).collect();
        Self { accounts, codes }
    }

    /// The code of the client's broker account, or the client's own.
    pub fn of<'a>(&'a self, client: &'a Arc<str>) -> &'a Arc<str> {
        self.accounts.get(&**client).map_or(client, |a| &a.name)
    }

    /// For whom a limit on what they hold together has to be entered.
    pub fn scope_of(&self, client: &str) -> Scope {
        match self.accounts.get(client) {
            Some(account) => Scope::BrokerAccount(account.code.clone()),
            None => Scope::Client(client.into()),
        }
    }

    /// The same for what `of` gave.
    pub fn scope(&self, holder: &str) -> Scope {
        match self.codes.get(holder) {
            Some(account) => Scope::BrokerAccount(account.clone()),
            None => Scope::Client(holder.into()),
        }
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
        let scopes = [holders.scope_of("C2"), holders.scope_of("C3")];
        assert_eq!(scopes, [Scope::BrokerAccount("B1".into()), Scope::Client("C3".into())]);

        let clients = vec![client("C1", Some("B1")), client("B1", None)];
        let holders = Holders::new(&Snapshot { clients, ..Snapshot::default() });
        assert_eq!(&**holders.of(&"C1".into()), "B1 (broker account)", "B1 is somebody else");
        assert_eq!(holders.scope_of("C1"), Scope::BrokerAccount("B1".into()));
        assert_eq!(holders.scope("B1 (broker account)"), Scope::BrokerAccount("B1".into()));
        assert_eq!(holders.scope("B1"), Scope::Client("B1".into()));
    }
}
