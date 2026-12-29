//! Users and roles, for administrators.

use std::collections::HashMap;

use access::{NewUser, Right, Role, User, UserChange};
use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Answer, Named, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

#[derive(Serialize)]
pub struct Users {
    pub users: Vec<UserLine>,
}

#[derive(Serialize)]
pub struct UserLine {
    pub id: i32,
    pub username: String,
    pub display_name: String,
    pub role: &'static str,
    pub role_name: &'static str,
    pub is_disabled: bool,
    /// Only while the user is locked.
    pub locked_until: Option<Timestamp>,
    pub signed_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub clients: i64,
    pub sessions: i64,
    /// Goes back with every change.
    pub version: i32,
}

impl UserLine {
    pub fn new(user: User, now: Timestamp) -> Self {
        Self {
            locked_until: user.locked_until.filter(|_| user.is_locked(now)),
            id: user.id,
            username: user.name,
            display_name: user.display_name,
            role: user.role.code(),
            role_name: user.role.in_words(),
            is_disabled: user.is_disabled,
            signed_in_at: user.signed_in_at,
            created_at: user.created_at,
            clients: user.clients,
            sessions: user.sessions,
            version: user.version,
        }
    }
}

pub async fn list(State(web): Web) -> Answer<Users> {
    let now = Timestamp::now();
    let users = web.access.users(now).await?.into_iter().map(|user| UserLine::new(user, now)).collect();
    Ok(Json(Users { users }))
}

#[derive(Serialize)]
pub struct RoleLine {
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub rights: Vec<&'static str>,
    /// Then nobody needs to give clients to its users.
    pub sees_all_clients: bool,
}

pub fn role_lines() -> Vec<RoleLine> {
    let line = |role: Role| RoleLine {
        code: role.code(),
        name: role.in_words(),
        description: role.description(),
        rights: role.rights().into_iter().map(Right::in_words).collect(),
        sees_all_clients: role.may(Right::SeeAllClients),
    };
    Role::ALL.map(line).into()
}

pub async fn roles() -> Json<Vec<RoleLine>> {
    Json(role_lines())
}

fn role(code: &str) -> Result<Role, Problem> {
    code.parse().map_err(|problem: access::UnknownRole| Problem::unusable(problem.to_string()))
}

#[derive(Deserialize)]
pub struct Add {
    username: String,
    display_name: String,
    role: String,
    password: String,
}

#[derive(Serialize)]
pub struct Added {
    pub id: i32,
}

pub async fn add(State(web): Web, asker: Asker, Sent(new): Sent<Add>) -> Answer<Added> {
    let new =
        NewUser { name: new.username, display_name: new.display_name, role: role(&new.role)?, password: new.password };
    Ok(Json(Added { id: web.access.add_user(new, &asker.doer).await? }))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WantedChange {
    DisplayName(String),
    Role(String),
    Password(String),
    Clients(Vec<String>),
    Disable,
    Enable,
    Unlock,
    SignOut,
}

#[derive(Deserialize)]
pub struct Change {
    /// As the screen had it.
    version: i32,
    change: WantedChange,
}

#[derive(Serialize)]
pub struct Changed {
    pub version: i32,
}

pub async fn change(
    State(web): Web,
    asker: Asker,
    Named(id): Named<i32>,
    Sent(Change { version, change }): Sent<Change>,
) -> Answer<Changed> {
    let change = match change {
        WantedChange::DisplayName(name) => UserChange::DisplayName(name),
        WantedChange::Role(code) => UserChange::Role(role(&code)?),
        WantedChange::Password(password) => UserChange::Password(password),
        WantedChange::Clients(codes) => UserChange::Clients(codes),
        WantedChange::Disable => UserChange::Disable,
        WantedChange::Enable => UserChange::Enable,
        WantedChange::Unlock => UserChange::Unlock,
        WantedChange::SignOut => UserChange::SignOut,
    };
    let now = Timestamp::now();
    let version = web.access.change_user(Some(&asker.person), id, version, change, &asker.doer, now).await?;
    Ok(Json(Changed { version }))
}

#[derive(Serialize)]
pub struct ClientsOfUser {
    pub clients: Vec<GivenClient>,
}

#[derive(Serialize)]
pub struct GivenClient {
    pub code: String,
    /// Empty when the client list does not have this code.
    pub name: Option<String>,
}

pub async fn clients(State(web): Web, Named(id): Named<i32>) -> Answer<ClientsOfUser> {
    let codes = web.access.clients_of(id).await?;
    let mut names: HashMap<String, String> =
        reference::client_names(&mut *web.database.acquire().await?, &codes).await?.into_iter().collect();
    let given = |code: String| GivenClient { name: names.remove(&code), code };
    Ok(Json(ClientsOfUser { clients: codes.into_iter().map(given).collect() }))
}
