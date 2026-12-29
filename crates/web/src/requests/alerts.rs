//! The alerts of a day, and that somebody has seen them.

use std::collections::{HashMap, HashSet};

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use jiff::civil::Date;
use limits::{About, Acknowledgement, IndexLook, IndexSide, Reason, Severity, StoredAlert};
use reference::ContractName;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Answer, Asked, Sent, Web, newest_day};
use crate::guard::Asker;
use crate::live::sees_alert;
use crate::problem::Problem;

/// More than a day has, and what one request can do in a moment.
const MOST_AT_ONCE: usize = 5_000;
const LONGEST_COMMENT: usize = 1_000;

#[derive(Serialize)]
pub struct Alerts {
    /// Empty when no day is loaded.
    pub day: Option<Date>,
    pub alerts: Vec<AlertLine>,
}

#[derive(Serialize)]
pub struct AlertLine {
    pub number: i64,
    /// The code of a client, or of a broker account whose clients count as one.
    pub who: String,
    pub is_account: bool,
    pub name: Option<String>,
    pub kind: String,
    pub severity: &'static str,
    pub segment: Option<String>,
    pub underlying: Option<String>,
    pub contract: Option<String>,
    pub message: String,
    pub raised_at: Timestamp,
    pub breached_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub acknowledged_at: Option<Timestamp>,
    pub acknowledged_by: Option<String>,
    pub comment: Option<String>,
    /// Nobody has seen it as bad as it is.
    pub is_unseen: bool,
}

/// What was checked, as a heading. `rules` has the names of the desk's rules by number.
fn kind(reason: Reason, rules: &HashMap<i64, String>) -> String {
    let name = match reason {
        Reason::Limit(limited) => limited.name(),
        Reason::FundsMissing => "No funds entered",
        Reason::Banned => "Stock in the ban period",
        Reason::AddedInBan => "Position added in the ban period",
        Reason::IndexOptions(side, look) => {
            let side = match side {
                IndexSide::Net => "net",
                IndexSide::Long => "long side",
                IndexSide::Short => "short side",
            };
            let when = match look {
                IndexLook::DuringTheDay => "",
                IndexLook::EndOfDay => " at the end of the day",
            };
            return format!("Index options, {side}{when}");
        }
        // a rule that was removed since has no name any more
        Reason::Rule(id) => return rules.get(&id).cloned().unwrap_or_else(|| "Rule of the desk".into()),
        Reason::TradeForTrade => "Share in trade for trade",
        Reason::SoldBelowWorth => "Option sold below its worth",
        Reason::UnknownClient => "Trades without a client",
        Reason::ClosedClient => "Closed client",
        Reason::SelfTrade => "Trade with oneself",
        Reason::CrossTrade => "Trade between two clients",
    };
    name.into()
}

impl AlertLine {
    pub fn new(stored: StoredAlert, names: &Names) -> Self {
        let is_unseen = stored.is_unseen();
        let StoredAlert { alert, acknowledged } = stored;
        let (segment, underlying, contract) = names.place(alert.subject.about);
        let (acknowledged_at, acknowledged_by, comment) = match acknowledged {
            Some(seen) => (Some(seen.at), Some(seen.by), Some(seen.comment).filter(|c| !c.is_empty())),
            None => (None, None, None),
        };
        let client = names.clients.get(&*alert.subject.who);
        let account = names.accounts.get(&*alert.subject.who).filter(|_| client.is_none());
        Self {
            number: alert.number,
            is_account: account.is_some(),
            name: client.or(account).cloned(),
            who: alert.subject.who.to_string(),
            kind: kind(alert.subject.reason, &names.rules),
            severity: alert.severity.code(),
            segment,
            underlying,
            contract,
            message: alert.message,
            raised_at: alert.raised_at,
            breached_at: alert.breached_at,
            ended_at: alert.ended_at,
            acknowledged_at,
            acknowledged_by,
            comment,
            is_unseen,
        }
    }
}

/// Names of what alerts are about.
#[derive(Default)]
pub struct Names {
    pub clients: HashMap<String, String>,
    pub accounts: HashMap<String, String>,
    pub underlyings: HashMap<i64, String>,
    pub contracts: HashMap<i64, ContractName>,
    pub rules: HashMap<i64, String>,
}

impl Names {
    async fn of(db: &mut sqlx::PgConnection, alerts: &[StoredAlert]) -> Result<Self, sqlx::Error> {
        let codes: HashSet<&str> = alerts.iter().map(|a| &*a.alert.subject.who).collect();
        let codes: Vec<String> = codes.into_iter().map(str::to_string).collect();
        let (mut underlyings, mut contracts) = (HashSet::new(), HashSet::new());
        for alert in alerts {
            match alert.alert.subject.about {
                About::Underlying(id) => _ = underlyings.insert(id),
                About::Contract(id) => _ = contracts.insert(id),
                About::Everything | About::Segment(_) => {}
            }
        }
        Ok(Self {
            clients: reference::client_names(db, &codes).await?.into_iter().collect(),
            accounts: reference::broker_account_names(db).await?.into_iter().collect(),
            underlyings: reference::underlying_names(db, &underlyings.into_iter().collect::<Vec<_>>()).await?,
            contracts: reference::contract_names(db, &contracts.into_iter().collect::<Vec<_>>()).await?,
            rules: rule_names(db).await?,
        })
    }

    /// Segment, underlying and contract, as far as the alert is about one.
    fn place(&self, about: About) -> (Option<String>, Option<String>, Option<String>) {
        match about {
            About::Everything => (None, None, None),
            About::Segment(segment) => (Some(segment.to_string()), None, None),
            About::Underlying(id) => (None, self.underlyings.get(&id).cloned(), None),
            About::Contract(id) => match self.contracts.get(&id) {
                Some(c) => (Some(c.segment.to_string()), Some(c.underlying.clone()), Some(c.identity.to_string())),
                None => (None, None, None),
            },
        }
    }
}

async fn rule_names(db: &mut sqlx::PgConnection) -> Result<HashMap<i64, String>, sqlx::Error> {
    Ok(limits::read_rules(db).await?.into_iter().map(|rule| (rule.id, rule.line.name)).collect())
}

#[derive(Deserialize)]
pub struct Which {
    /// Without it, the newest day that is loaded.
    day: Option<Date>,
}

pub async fn list(State(web): Web, asker: Asker, Asked(which): Asked<Which>) -> Answer<Alerts> {
    let mut db = web.database.acquire().await?;
    let day = match which.day {
        Some(day) => Some(day),
        None => newest_day(&mut db).await?,
    };
    let Some(day) = day else { return Ok(Json(Alerts { day: None, alerts: Vec::new() })) };
    let mut alerts = limits::read_alerts(&mut db, day).await?;
    alerts.retain(|a| sees_alert(&asker.person, &a.alert.subject.who, &a.alert.subject.reason.code()));
    let names = Names::of(&mut db, &alerts).await?;
    Ok(Json(Alerts { day: Some(day), alerts: alerts.into_iter().map(|a| AlertLine::new(a, &names)).collect() }))
}

/// How many alerts of the present day nobody has seen as bad as they are.
#[derive(Default, Serialize)]
pub struct WaitingAlerts {
    pub breaches: usize,
    pub warnings: usize,
}

pub async fn waiting(State(web): Web, asker: Asker) -> Answer<WaitingAlerts> {
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else { return Ok(Json(WaitingAlerts::default())) };
    let mut out = WaitingAlerts::default();
    for stored in limits::read_alerts(&mut db, day).await? {
        let subject = &stored.alert.subject;
        if stored.is_unseen() && sees_alert(&asker.person, &subject.who, &subject.reason.code()) {
            match stored.alert.severity {
                Severity::Breach => out.breaches += 1,
                Severity::Warning => out.warnings += 1,
            }
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct Seen {
    day: Date,
    numbers: Vec<i64>,
    #[serde(default)]
    comment: String,
}

#[derive(Serialize)]
pub struct Acknowledged {
    pub acknowledged: usize,
    /// Somebody else was faster.
    pub already: usize,
}

pub async fn acknowledge(State(web): Web, asker: Asker, Sent(seen): Sent<Seen>) -> Answer<Acknowledged> {
    let comment = seen.comment.trim().to_string();
    if comment.chars().count() > LONGEST_COMMENT {
        return Err(Problem::unusable_field("comment", format!("A comment has at most {LONGEST_COMMENT} characters.")));
    }
    let wanted: HashSet<i64> = seen.numbers.into_iter().collect();
    if wanted.is_empty() || wanted.len() > MOST_AT_ONCE {
        return Err(Problem::unusable(format!("Between 1 and {MOST_AT_ONCE} alerts can be acknowledged at once.")));
    }
    let mut tx = web.database.begin().await?;
    let mut alerts = limits::read_alerts(&mut tx, seen.day).await?;
    alerts.retain(|a| wanted.contains(&a.alert.number));
    if alerts.len() < wanted.len() {
        return Err(Problem::not_there("One of these alerts"));
    }
    let count = alerts.len();
    alerts.retain(StoredAlert::is_unseen);
    let by = asker.person.name.clone();
    let mark = Acknowledgement { at: Timestamp::now(), by, comment };
    for alert in &alerts {
        limits::acknowledge(&mut tx, alert.alert.number, &mark).await?;
    }
    if !alerts.is_empty() {
        let line = |a: &StoredAlert| format!("{}: {}", a.alert.subject.who, a.alert.message);
        let subject = match &alerts[..] {
            [one] => {
                format!("{}, {}", one.alert.subject.who, kind(one.alert.subject.reason, &rule_names(&mut tx).await?))
            }
            many => format!("{} alerts", many.len()),
        };
        let after = json!({ "Comment": mark.comment, "Alerts": alerts.iter().map(line).collect::<Vec<_>>() });
        access::record(&mut tx, &asker.doer, Entry::new(Action::AlertsAcknowledged, subject).now_is(after)).await?;
    }
    tx.commit().await?;
    Ok(Json(Acknowledged { acknowledged: alerts.len(), already: count - alerts.len() }))
}
