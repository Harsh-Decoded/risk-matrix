//! The audit log.

use access::{Action, Recorded, Wanted};
use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Answer, Asked, Web};

const AT_ONCE: i64 = 1000;

#[derive(Deserialize)]
pub struct Filter {
    user: Option<String>,
    action: Option<String>,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    before_id: Option<i64>,
}

#[derive(Serialize)]
pub struct Entries {
    /// Newest first.
    pub entries: Vec<EntryLine>,
    /// There are older ones: ask again with the last id.
    pub has_more: bool,
}

#[derive(Serialize)]
pub struct EntryLine {
    pub id: i64,
    pub at: Timestamp,
    pub user: Option<String>,
    pub address: Option<String>,
    pub action: String,
    pub action_name: String,
    pub subject: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub trace: Option<String>,
}

impl From<Recorded> for EntryLine {
    fn from(entry: Recorded) -> Self {
        Self {
            action_name: Action::words_of(&entry.action).to_string(),
            id: entry.id,
            at: entry.at,
            user: entry.user,
            address: entry.address,
            action: entry.action,
            subject: entry.subject,
            before: entry.before,
            after: entry.after,
            trace: entry.trace_id,
        }
    }
}

pub async fn entries(State(web): Web, Asked(filter): Asked<Filter>) -> Answer<Entries> {
    let Filter { user, action, from, until, before_id } = filter;
    // one more than is shown tells whether there are older ones
    let wanted = Wanted { user, action, from, until, before_id, limit: AT_ONCE + 1 };
    let mut found = access::read_audit(&mut *web.database.acquire().await?, &wanted).await?;
    let has_more = found.len() as i64 > AT_ONCE;
    found.truncate(AT_ONCE as usize);
    Ok(Json(Entries { entries: found.into_iter().map(EntryLine::from).collect(), has_more }))
}

#[derive(Serialize)]
pub struct AuditChoices {
    pub users: Vec<String>,
    pub actions: Vec<ActionChoice>,
}

#[derive(Serialize)]
pub struct ActionChoice {
    pub code: String,
    pub name: String,
}

/// What the lists above the log offer.
pub async fn choices(State(web): Web) -> Answer<AuditChoices> {
    let (users, actions) = access::audit_choices(&mut *web.database.acquire().await?).await?;
    let choice = |code: String| ActionChoice { name: Action::words_of(&code).to_string(), code };
    Ok(Json(AuditChoices { users, actions: actions.into_iter().map(choice).collect() }))
}
