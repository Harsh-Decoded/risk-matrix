//! What core has said so far, put together: whoever opens a page later needs all of it.

use std::collections::BTreeMap;

use rpc::live::{
    Accounts, Alerts, Bans, Client, Contract, IndexOptions, MarginFiles, Mark, Position, State, Underlying, Update,
};

#[derive(Default)]
pub struct Book {
    day: String,
    at: i64,
    missing_sources: Vec<String>,
    contracts: BTreeMap<i64, Contract>,
    underlyings: BTreeMap<i64, Underlying>,
    marks: BTreeMap<i64, Mark>,
    clients: BTreeMap<String, Known>,
    accounts: Accounts,
    margin_files: MarginFiles,
    alerts: Alerts,
    bans: Bans,
    index_options: IndexOptions,
}

#[derive(Default)]
struct Known {
    positions: BTreeMap<i64, Position>,
    state: State,
}

impl Book {
    pub fn take(&mut self, update: &Update) {
        if update.whole {
            *self = Self::default();
        }
        self.day.clone_from(&update.day);
        self.at = update.at;
        self.missing_sources.clone_from(&update.missing_sources);
        self.contracts.extend(update.contracts.iter().map(|c| (c.id, c.clone())));
        self.underlyings.extend(update.underlyings.iter().map(|u| (u.id, u.clone())));
        self.marks.extend(update.marks.iter().map(|m| (m.contract, m.clone())));
        for client in &update.clients {
            let known = self.clients.entry(client.code.clone()).or_default();
            known.positions.extend(client.positions.iter().map(|p| (p.contract, *p)));
            client.gone.iter().for_each(|contract| _ = known.positions.remove(contract));
            if let Some(state) = &client.state {
                known.state.clone_from(state);
            }
        }
        if let Some(accounts) = &update.accounts {
            self.accounts.clone_from(accounts);
        }
        if let Some(files) = &update.margin_files {
            self.margin_files.clone_from(files);
        }
        if let Some(alerts) = &update.alerts {
            self.alerts.clone_from(alerts);
        }
        if let Some(bans) = &update.bans {
            self.bans.clone_from(bans);
        }
        if let Some(index_options) = &update.index_options {
            self.index_options.clone_from(index_options);
        }
    }

    /// As if core said it now for the first time. What pages ask for by themselves is left out.
    pub fn whole(&self) -> Update {
        let client = |(code, known): (&String, &Known)| Client {
            code: code.clone(),
            positions: known.positions.values().copied().collect(),
            gone: Vec::new(),
            state: Some(known.state.clone()),
        };
        Update {
            whole: true,
            day: self.day.clone(),
            at: self.at,
            missing_sources: self.missing_sources.clone(),
            contracts: self.contracts.values().cloned().collect(),
            underlyings: self.underlyings.values().cloned().collect(),
            marks: self.marks.values().cloned().collect(),
            clients: self.clients.iter().map(client).collect(),
            accounts: Some(self.accounts.clone()),
            alerts: None,
            bans: None,
            index_options: None,
            margin_files: Some(self.margin_files.clone()),
        }
    }

    pub fn alerts(&self) -> &Alerts {
        &self.alerts
    }

    pub fn bans(&self) -> &Bans {
        &self.bans
    }

    pub fn index_options(&self) -> &IndexOptions {
        &self.index_options
    }

    /// A contract with what goes with it.
    pub fn contract(&self, id: i64) -> Option<(&Contract, Option<&Underlying>, Option<&Mark>)> {
        let contract = self.contracts.get(&id)?;
        Some((contract, self.underlyings.get(&contract.underlying), self.marks.get(&id)))
    }
}
