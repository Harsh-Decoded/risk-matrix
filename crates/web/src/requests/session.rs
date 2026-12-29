//! Signing in and out.

use access::{Person, Right};
use axum::Json;
use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{DONE, Sent, Web};
use crate::guard::{Asker, Visitor, cookie};
use crate::problem::Problem;

#[derive(Deserialize)]
pub struct SignIn {
    username: String,
    password: String,
}

/// Who is signed in, and what the menu may show.
#[derive(Serialize)]
pub struct SignedInUser {
    pub id: i32,
    pub username: String,
    pub display_name: String,
    pub role: &'static str,
    pub role_name: &'static str,
    pub rights: Vec<&'static str>,
}

impl From<&Person> for SignedInUser {
    fn from(person: &Person) -> Self {
        Self {
            id: person.id,
            username: person.name.clone(),
            display_name: person.display_name.clone(),
            role: person.role.code(),
            role_name: person.role.in_words(),
            rights: person.role.rights().into_iter().map(Right::code).collect(),
        }
    }
}

pub async fn sign_in(State(web): Web, Visitor(doer): Visitor, Sent(typed): Sent<SignIn>) -> Result<Response, Problem> {
    let (token, person) = web.access.sign_in(&typed.username, typed.password, doer, Timestamp::now()).await?;
    let user = Json(SignedInUser::from(&*person));
    Ok(([(SET_COOKIE, cookie(Some(&token), web.is_https))], user).into_response())
}

pub async fn who(asker: Asker) -> Json<SignedInUser> {
    Json(SignedInUser::from(&*asker.person))
}

pub async fn sign_out(State(web): Web, asker: Asker) -> Result<Response, Problem> {
    web.access.sign_out(&asker.token, &asker.person, &asker.doer).await?;
    Ok(([(SET_COOKIE, cookie(None, web.is_https))], DONE).into_response())
}
