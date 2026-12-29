//! The requests of the screens, one file for each subject. Every form of a question or an answer stands beside the
//! request that uses it, and `contract` hands the answers to the screens' own checks.

mod audit;
mod clients;
#[cfg(test)]
mod contract;
mod export;
mod health;
mod saved;
mod session;
mod users;

use std::sync::Arc;

use access::Right;
use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, State};
use serde::Serialize;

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

pub fn all(shared: Arc<Shared>) -> Requests {
    const USERS: crate::router::Needs = One(&[Right::ManageUsers]);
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
