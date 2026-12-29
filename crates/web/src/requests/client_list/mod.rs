//! The client list and the broker accounts: what is in them, a change of one line, and a whole list.

mod lines;
mod unknown;

use std::collections::BTreeMap;

use access::{Action, Doer, Entry};
use axum::Json;
use axum::extract::State;
use reference::{BrokerAccount, Client, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use self::lines::Listed;
pub use self::lines::{AccountFields, ClientFields};
pub use self::unknown::unknown;
#[cfg(test)]
pub use self::unknown::{Unknown, UnknownTraders};
use super::{Answer, DONE, Done, Sent, Web};
use crate::Shared;
use crate::guard::Asker;
use crate::problem::{Problem, sentence};

/// The record of a list names this many clients one by one. A first list has thousands, and nobody reads them there.
const NAMED_AT_MOST: usize = 500;

#[derive(Serialize)]
pub struct ClientList {
    pub clients: Vec<ClientFields>,
    pub accounts: Vec<AccountFields>,
}

pub async fn everybody(State(web): Web) -> Answer<ClientList> {
    let mut db = web.database.acquire().await?;
    Ok(Json(ClientList {
        clients: Client::all(&mut db).await?.iter().map(Listed::fields).collect(),
        accounts: BrokerAccount::all(&mut db).await?.iter().map(Listed::fields).collect(),
    }))
}

/// Without `was` the line is new.
#[derive(Deserialize)]
pub struct Change<F> {
    /// As the screen had it.
    was: Option<F>,
    now: F,
}

pub async fn save_client(State(web): Web, asker: Asker, Sent(change): Sent<Change<ClientFields>>) -> Answer<Done> {
    let code = change.was.as_ref().map(|was| was.code.clone());
    save::<Client>(&web, &asker.doer, code, change).await
}

pub async fn save_account(State(web): Web, asker: Asker, Sent(change): Sent<Change<AccountFields>>) -> Answer<Done> {
    let code = change.was.as_ref().map(|was| was.code.clone());
    save::<BrokerAccount>(&web, &asker.doer, code, change).await
}

/// `code` is that of the line which is changed.
async fn save<T: Listed>(web: &Shared, doer: &Doer, code: Option<String>, change: Change<T::Fields>) -> Answer<Done> {
    let mut tx = web.database.begin().await?;
    reference::raise_data_version(&mut tx).await?;
    let all = T::all(&mut tx).await?;
    let known = code.and_then(|code| all.iter().find(|line| line.code() == code));
    if known.map(T::fields) != change.was {
        return Err(Problem::changed_meanwhile());
    }
    let now = T::typed(&change.now, known)?;
    match known {
        Some(known) if known.code() != now.code() => {
            return Err(Problem::unusable_field(
                "code",
                "A code stays as it is, because positions and limits go by it.",
            ));
        }
        None if all.iter().any(|line| line.code() == now.code()) => {
            return Err(Problem::unusable_field("code", format!("There is {} with this code already.", T::ONE)));
        }
        _ => {}
    }
    T::store(&mut tx, std::slice::from_ref(&now)).await?;
    let before = known.map(T::for_the_record);
    let entry = Entry { before, ..Entry::new(T::SAVED, now.code()).now_is(now.for_the_record()) };
    access::record(&mut tx, doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

#[derive(Deserialize)]
pub struct List {
    /// What stands in the file.
    text: String,
    /// Says what would become of it, and stores nothing.
    is_trial: bool,
}

/// What became of a list, or would become of it.
#[derive(Serialize)]
pub struct ListResult {
    pub new: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged: usize,
    /// They are not in the file and stay as they are.
    pub not_listed: usize,
    pub refused: Vec<RefusedLines>,
    /// Why the list cannot be loaded at all.
    pub problems: Vec<String>,
}

#[derive(Serialize)]
pub struct RefusedLines {
    pub reason: String,
    pub lines: usize,
    pub first_line: u64,
}

pub async fn load_clients(State(web): Web, asker: Asker, Sent(list): Sent<List>) -> Answer<ListResult> {
    load::<Client>(&web, &asker.doer, list).await
}

pub async fn load_accounts(State(web): Web, asker: Asker, Sent(list): Sent<List>) -> Answer<ListResult> {
    load::<BrokerAccount>(&web, &asker.doer, list).await
}

async fn load<T: Listed>(web: &Shared, doer: &Doer, list: List) -> Answer<ListResult> {
    let read = T::list(list.text.as_bytes()).map_err(|problem| Problem::unusable(sentence(&problem.to_string())))?;
    let mut tx = web.database.begin().await?;
    reference::raise_data_version(&mut tx).await?;
    let before: BTreeMap<String, T> =
        T::all(&mut tx).await?.into_iter().map(|line| (line.code().to_string(), line)).collect();
    let now: BTreeMap<&str, &T> = read.good.iter().map(|line| (line.code(), line)).collect();
    let codes = |wanted: fn(Option<&T>, &T) -> bool| -> Vec<String> {
        now.iter().filter(|(code, line)| wanted(before.get(**code), line)).map(|(code, _)| (*code).into()).collect()
    };
    let new = codes(|before, _| before.is_none());
    let changed = codes(|before, now| before.is_some_and(|before| before != now));
    let problems = match T::store(&mut tx, &read.good).await {
        Err(StoreError::Clients(problems)) => problems.iter().map(|p| sentence(p)).collect(),
        stored => stored.map(|()| vec![])?,
    };
    if !list.is_trial && !problems.is_empty() {
        return Err(Problem::unusable(problems.join(" ")));
    }
    if !list.is_trial && new.len() + changed.len() > 0 {
        let subject = format!("{} new, {} changed", new.len(), changed.len());
        let was = record(&changed, |code| before.get(code));
        let is = record(changed.iter().chain(&new), |code| now.get(code).copied());
        access::record(&mut tx, doer, Entry::new(Action::ClientListLoaded, subject).change(was, is)).await?;
        tx.commit().await?;
    }
    let refused = read.bad.reasons().map(|(reason, count)| RefusedLines {
        reason: sentence(reason),
        lines: count.lines,
        first_line: count.first_line,
    });
    Ok(Json(ListResult {
        unchanged: now.len() - new.len() - changed.len(),
        not_listed: before.keys().filter(|code| !now.contains_key(code.as_str())).count(),
        refused: refused.collect(),
        new,
        changed,
        problems,
    }))
}

fn record<'a, T: Listed + 'a>(
    codes: impl IntoIterator<Item = &'a String>,
    find: impl Fn(&str) -> Option<&'a T>,
) -> Value {
    let mut codes = codes.into_iter();
    let named = codes.by_ref().take(NAMED_AT_MOST);
    let mut out: Map<String, Value> =
        named.filter_map(|code| Some((code.clone(), find(code)?.for_the_record()))).collect();
    let more = codes.count();
    if more > 0 {
        out.insert("Not named here".into(), more.into());
    }
    out.into()
}
