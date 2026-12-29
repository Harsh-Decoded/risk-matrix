//! What one open page is told: what it asked for, and only of clients that its user may see.

use std::collections::BTreeSet;
use std::sync::Arc;

use access::{Person, Right};
use limits::Reason;
use rpc::live::{Alerts, Mark, Underlying, Update};
use serde::Deserialize;

use super::book::Book;
use super::{Known, Live, Message, News};

/// What a page sends. It replaces what the page wanted before.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Wants {
    /// Positions, margins and everything about clients. Alerts come in any case.
    pub book: bool,
}

/// Whether an alert about `who` is for this person. One about a trade between two clients names the other one.
pub fn sees_alert(person: &Person, who: &str, reason: &str) -> bool {
    person.may(Right::SeeAllClients) || (person.may_see(who) && Reason::from_code(reason) != Some(Reason::CrossTrade))
}

/// What a page is told of the news.
pub enum Told {
    Nothing,
    Everything,
    Part(Message),
}

pub struct Page {
    pub person: Arc<Person>,
    wants: Wants,
    /// Contracts that a page with only some clients knows. What others hold is nothing for its user.
    contracts: BTreeSet<i64>,
    underlyings: BTreeSet<i64>,
}

impl Page {
    pub fn new(person: Arc<Person>) -> Self {
        Self { person, wants: Wants::default(), contracts: BTreeSet::new(), underlyings: BTreeSet::new() }
    }

    fn sees_everybody(&self) -> bool {
        self.person.may(Right::SeeAllClients)
    }

    /// Whether that is something else than before, so that the page has to be told everything again.
    pub fn want(&mut self, wants: Wants) -> bool {
        std::mem::replace(&mut self.wants, wants) != wants
    }

    /// Everything that the page may know now.
    pub fn whole(&mut self, known: &Known) -> Vec<Message> {
        let mut out = vec![Message::Problem { message: known.problem.clone() }];
        let Some(book) = &known.book else { return out };
        out.push(Message::Alerts(self.own_alerts(book.alerts())));
        if self.wants.book {
            out.push(Message::Book(self.own_part(&book.whole(), book).into()));
        }
        out
    }

    pub fn read(&mut self, news: &News, live: &Live) -> Told {
        match &*news.message {
            Message::Book(_) if !self.wants.book => Told::Nothing,
            Message::Book(update) if !self.sees_everybody() => {
                let known = live.known();
                let Some(book) = &known.book else { return Told::Nothing };
                Told::Part(Message::Book(self.own_part(update, book).into()))
            }
            Message::Alerts(alerts) if !self.sees_everybody() => Told::Part(Message::Alerts(self.own_alerts(alerts))),
            _ => Told::Everything,
        }
    }

    fn own_alerts(&self, alerts: &Alerts) -> Alerts {
        Alerts { open: alerts.open.iter().filter(|a| sees_alert(&self.person, &a.who, &a.reason)).cloned().collect() }
    }

    /// `book` has at least what is in `update`.
    fn own_part(&mut self, update: &Update, book: &Book) -> Update {
        if self.sees_everybody() {
            return update.clone();
        }
        let mut out = Update {
            whole: update.whole,
            day: update.day.clone(),
            at: update.at,
            missing_sources: update.missing_sources.clone(),
            margin_files: update.margin_files.clone(),
            ..Update::default()
        };
        if update.whole {
            self.contracts.clear();
            self.underlyings.clear();
        }
        let knows = |mark: &&Mark| self.contracts.contains(&mark.contract);
        out.marks = update.marks.iter().filter(knows).cloned().collect();
        let knows = |underlying: &&Underlying| self.underlyings.contains(&underlying.id);
        out.underlyings = update.underlyings.iter().filter(knows).cloned().collect();
        out.clients = update.clients.iter().filter(|c| self.person.may_see(&c.code)).cloned().collect();
        let held: BTreeSet<i64> = out.clients.iter().flat_map(|c| &c.positions).map(|p| p.contract).collect();
        for contract in held {
            self.tell_contract(contract, book, &mut out);
        }
        out
    }

    fn tell_contract(&mut self, id: i64, book: &Book, out: &mut Update) {
        if !self.contracts.insert(id) {
            return;
        }
        let Some((contract, underlying, mark)) = book.contract(id) else { return };
        out.contracts.push(contract.clone());
        out.marks.extend(mark.cloned());
        if self.underlyings.insert(contract.underlying) {
            out.underlyings.extend(underlying.cloned());
        }
    }
}
