//! Lines that the desk enters. The screens have them as the desk's own lists do: fields with names, all of them texts.

use std::collections::BTreeMap;

use limits::{LimitChange, Scope};
use reference::Fault;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::problem::Problem;

/// What stands in the fields of a line. An empty field is left out.
pub type Fields = BTreeMap<String, String>;

#[derive(Serialize)]
pub struct Lines {
    pub lines: Vec<Fields>,
}

pub fn fields<'a>(all: impl IntoIterator<Item = (&'a str, Option<String>)>) -> Fields {
    all.into_iter().filter_map(|(field, text)| Some((field.to_string(), text?))).collect()
}

/// Finds the text of a field, as the lines are read.
pub fn field_of<'a>(fields: &'a Fields) -> impl Fn(&str) -> Option<&'a str> {
    |name| fields.get(name).map(String::as_str)
}

pub fn text(number: Decimal) -> String {
    number.normalize().to_string()
}

/// Without `was` the line is new, without `now` it goes away.
#[derive(Deserialize)]
pub struct Change {
    /// As the screen had it.
    was: Option<Fields>,
    now: Option<Fields>,
}

/// The same, read. At least one of them is there.
pub struct Changed<T> {
    pub was: Option<T>,
    pub now: Option<T>,
}

impl Change {
    pub fn read<T>(&self, read: impl Fn(&Fields) -> Result<T, Fault>) -> Result<Changed<T>, Problem> {
        let line = |fields: &Option<Fields>| fields.as_ref().map(&read).transpose();
        let changed = Changed { was: line(&self.was)?, now: line(&self.now)? };
        if changed.was.is_none() && changed.now.is_none() {
            return Err(Problem::unusable("There is nothing to change."));
        }
        Ok(changed)
    }
}

impl<T> Changed<T> {
    pub fn line(&self) -> &T {
        self.now.as_ref().or(self.was.as_ref()).expect("one of them is there")
    }
}

/// `taken` is said when there is another line for the same.
pub fn done(change: LimitChange, taken: impl FnOnce() -> String) -> Result<(), Problem> {
    match change {
        LimitChange::Done => Ok(()),
        LimitChange::NotAsSeen => Err(Problem::changed_meanwhile()),
        LimitChange::IsTaken => Err(Problem::unusable(taken())),
        LimitChange::TooMany => Err(Problem::unusable("There are as many as there can be. Remove one first.")),
    }
}

pub fn scope_fields(scope: &Scope) -> [(&'static str, Option<String>); 2] {
    let (client, account) = match scope {
        Scope::Client(code) => (Some(code.clone()), None),
        Scope::BrokerAccount(code) => (None, Some(code.clone())),
        Scope::Everyone => (None, None),
    };
    [("client", client), ("broker_account", account)]
}

/// `C001`, `broker account A1`, `everyone`
pub fn whom(scope: &Scope) -> String {
    match scope {
        Scope::Client(code) => code.clone(),
        Scope::BrokerAccount(code) => format!("broker account {code}"),
        Scope::Everyone => "everyone".into(),
    }
}
