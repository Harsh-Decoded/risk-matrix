//! What the desk wants to hear of besides the limits: a figure, a condition on it, and whom it is for.

pub mod check;
pub mod condition;
pub mod figure;
pub mod line;

use std::collections::HashSet;

use reference::Snapshot;

use figure::Figure;
use line::RuleLine;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Never changes while the name of the rule stays.
    pub id: i64,
    pub line: RuleLine,
}

/// A rule that is in use.
#[derive(Debug)]
pub struct InUse {
    pub rule: Rule,
    /// The numbers of those that it names. `None`: it looks at all.
    underlyings: Option<HashSet<i64>>,
}

impl InUse {
    pub fn looks_at(&self, underlying: i64) -> bool {
        self.underlyings.as_ref().is_none_or(|named| named.contains(&underlying))
    }
}

#[derive(Debug, Default)]
pub struct Rules {
    all: Vec<InUse>,
    /// Whom and what they name that nobody knows.
    pub unknown: Vec<String>,
}

impl Rules {
    pub fn new(rules: Vec<Rule>, snapshot: &Snapshot) -> Self {
        let clients: HashSet<&str> = snapshot.clients.iter().map(|c| c.code.as_str()).collect();
        let accounts: HashSet<&str> = snapshot.broker_accounts.iter().map(|a| a.code.as_str()).collect();
        let symbols: HashSet<&str> = snapshot.underlyings.values().map(|u| u.symbol.as_str()).collect();
        let mut unknown = Vec::new();
        for Rule { line, .. } in &rules {
            for (what, names, known) in [
                ("client", &line.clients, &clients),
                ("broker account", &line.broker_accounts, &accounts),
                ("underlying", &line.underlyings, &symbols),
            ] {
                let not_known = names.iter().filter(|name| !known.contains(name.as_str()));
                unknown.extend(not_known.map(|name| format!("{what} {name} in the rule {}", line.name)));
            }
        }
        let named = |symbols: &[String]| {
            let of = snapshot.underlyings.iter().filter(|(_, u)| symbols.contains(&u.symbol)).map(|(id, _)| *id);
            (!symbols.is_empty()).then(|| of.collect())
        };
        let all = rules.into_iter().map(|rule| InUse { underlyings: named(&rule.line.underlyings), rule }).collect();
        Self { all, unknown }
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn of_client(&self, client: &str, account: Option<&str>) -> Vec<&InUse> {
        self.all.iter().filter(|r| r.rule.line.is_for(client, account)).collect()
    }

    /// Whether any rule looks at such a figure.
    pub fn need(&self, is_such: impl Fn(Figure) -> bool) -> bool {
        self.all.iter().any(|r| is_such(r.rule.line.figure))
    }
}
