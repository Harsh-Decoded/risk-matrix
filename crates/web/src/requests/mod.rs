//! The requests of the screens, one file for each subject. Every form of a question or an answer stands beside the
//! request that uses it, and `contract` hands the answers to the screens' own checks.

mod alerts;
mod audit;
mod bans;
mod calendar;
mod client_history;
mod client_list;
mod clients;
mod company_actions;
#[cfg(test)]
mod contract;
mod contracts;
mod day_load;
mod entered;
mod export;
mod funds;
mod health;
mod holders;
mod index_options;
mod limits;
mod margins;
mod opening;
mod order_systems;
mod quotes;
mod results;
mod rules;
mod saved;
mod scenarios;
mod session;
mod special_sessions;
mod trades;
mod underlyings;
mod users;

use std::sync::Arc;

use access::Right;
use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, State};
use jiff::civil::Date;
use kernel::{Segment, ist};
use serde::Serialize;
use sqlx::PgConnection;

use crate::Shared;
use crate::problem::Problem;
use crate::router::Needs::{Nothing, One, SignedIn};
use crate::router::Requests;

type Web = State<Arc<Shared>>;
type Answer<T> = Result<Json<T>, Problem>;

/// JSON that a screen sends.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(Problem))]
struct Sent<T>(T);

/// The part of the address after the question mark.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(Problem))]
struct Asked<T>(T);

/// Parts of the address itself.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Problem))]
struct Named<T>(T);

/// The answer when there is nothing to say.
#[derive(Serialize)]
struct Done {}

const DONE: Json<Done> = Json(Done {});

/// The trading day that everything is about now.
async fn newest_day(db: &mut PgConnection) -> Result<Option<Date>, sqlx::Error> {
    reference::newest_day(db, ist::now().date()).await
}

/// A segment by its code, such as `NSEFO`.
fn segment(code: &str) -> Result<Segment, Problem> {
    code.parse().map_err(|_| Problem::unusable("There is no such segment."))
}

pub fn all(shared: Arc<Shared>) -> Requests {
    const USERS: crate::router::Needs = One(&[Right::ManageUsers]);
    const SEE_LIMITS: crate::router::Needs = One(&[Right::SeeAllClients]);
    const SET_LIMITS: crate::router::Needs = One(&[Right::SetLimits]);
    const LOAD_DAYS: crate::router::Needs = One(&[Right::LoadDays]);
    const MANAGE_CLIENTS: crate::router::Needs = One(&[Right::ManageClients]);
    Requests::new(shared)
        .post("/api/session", Nothing, session::sign_in)
        .get("/api/session", SignedIn, session::who)
        .delete("/api/session", SignedIn, session::sign_out)
        .get("/api/users", USERS, users::list)
        .post("/api/users", USERS, users::add)
        .put("/api/users/{id}", USERS, users::change)
        .get("/api/users/{id}/clients", USERS, users::clients)
        .get("/api/roles", USERS, users::roles)
        .get("/api/client-names", One(&[Right::ManageUsers, Right::SeeOwnPositions]), clients::names)
        .get("/api/broker-account-names", SEE_LIMITS, clients::broker_accounts)
        .get("/api/clients", One(&[Right::SeeAllClients]), client_list::everybody)
        .put("/api/clients", MANAGE_CLIENTS, client_list::save_client)
        .post("/api/clients/list", MANAGE_CLIENTS, client_list::load_clients)
        .get("/api/clients/unknown", One(&[Right::SeeAllClients]), client_list::unknown)
        .put("/api/broker-accounts", MANAGE_CLIENTS, client_list::save_account)
        .post("/api/broker-accounts/list", MANAGE_CLIENTS, client_list::load_accounts)
        .get("/api/alerts", One(&[Right::SeeOwnPositions]), alerts::list)
        .get("/api/alerts/waiting", One(&[Right::SeeOwnPositions]), alerts::waiting)
        .post("/api/alerts/acknowledge", One(&[Right::AcknowledgeAlerts]), alerts::acknowledge)
        .get("/api/limits", SEE_LIMITS, limits::list)
        .put("/api/limits", SET_LIMITS, limits::change)
        .get("/api/index-options", One(&[Right::SeeOwnPositions]), index_options::positions)
        .get("/api/index-limits", SEE_LIMITS, index_options::limits)
        .put("/api/index-limits", SET_LIMITS, index_options::change_limits)
        .get("/api/rules", SEE_LIMITS, rules::list)
        .put("/api/rules", SET_LIMITS, rules::change)
        .get("/api/scenarios", One(&[Right::SeeOwnPositions]), scenarios::list)
        .put("/api/scenarios", SET_LIMITS, scenarios::change)
        .get("/api/scenarios/gains", One(&[Right::SeeOwnPositions]), scenarios::gains)
        .get("/api/bans", One(&[Right::SeeOwnPositions]), bans::list)
        .put("/api/bans", SET_LIMITS, bans::change_own)
        .get("/api/underlyings", One(&[Right::SeeOwnPositions]), underlyings::list)
        .get("/api/funds", SEE_LIMITS, funds::list)
        .put("/api/funds", SET_LIMITS, funds::change)
        .get("/api/trades", One(&[Right::SeeOwnPositions]), trades::list)
        .get("/api/order-systems", One(&[Right::SeeAllClients]), order_systems::state)
        .get("/api/contracts", One(&[Right::SeeOwnPositions]), contracts::find)
        .get("/api/contracts/day", One(&[Right::SeeOwnPositions]), contracts::day)
        .get("/api/margin-steps/{code}", One(&[Right::SeeOwnPositions]), margins::steps)
        .get("/api/deliveries", One(&[Right::SeeOwnPositions]), margins::deliveries)
        .get("/api/lot-margins", One(&[Right::SeeOwnPositions]), margins::per_lot)
        .get("/api/kept-margins", One(&[Right::SeeOwnPositions]), margins::kept)
        .get("/api/quotes", One(&[Right::SeeOwnPositions]), quotes::list)
        .get("/api/results", One(&[Right::SeeOwnPositions]), results::history)
        .get("/api/results/clients", One(&[Right::SeeOwnPositions]), client_history::history)
        .get("/api/results/month", One(&[Right::SeeOwnPositions]), results::month)
        .get("/api/results/positions", One(&[Right::SeeOwnPositions]), results::held)
        .get("/api/company-actions", One(&[Right::SeeOwnPositions]), company_actions::list)
        .get("/api/calendar", One(&[Right::SeeOwnPositions]), calendar::holidays)
        .get("/api/special-sessions", One(&[Right::SeeOwnPositions]), special_sessions::list)
        .put("/api/special-sessions", LOAD_DAYS, special_sessions::change)
        .get("/api/day-load", One(&[Right::SeeAllClients]), day_load::day)
        .post("/api/day-load", LOAD_DAYS, day_load::load)
        .get("/api/opening", One(&[Right::SeeAllClients]), opening::check)
        .post("/api/opening", LOAD_DAYS, opening::open_from_own)
        .get("/api/endings", One(&[Right::SeeAllClients]), opening::endings)
        .get("/api/runs", One(&[Right::SeeAllClients]), day_load::runs)
        .get("/api/audit", One(&[Right::SeeAudit]), audit::entries)
        .get("/api/audit/choices", One(&[Right::SeeAudit]), audit::choices)
        .get("/api/preferences", SignedIn, saved::preferences)
        .put("/api/preferences/{key}", SignedIn, saved::save_preference)
        .delete("/api/preferences/{key}", SignedIn, saved::remove_preference)
        .get("/api/layouts", SignedIn, saved::layouts)
        .post("/api/layouts", SignedIn, saved::add_layout)
        .put("/api/layouts/{id}", SignedIn, saved::change_layout)
        .delete("/api/layouts/{id}", SignedIn, saved::remove_layout)
        .put("/api/chosen-layout", SignedIn, saved::choose_layout)
        .post("/api/export", SignedIn, export::table)
        .get("/api/live", One(&[Right::SeeOwnPositions]), crate::live::socket::open)
        .get("/api/health", One(&[Right::SeeHealth]), health::programs)
}
