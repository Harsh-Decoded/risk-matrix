//! How a request is refused. One form for all of them, so that every screen can show it the same way.

use access::SignInProblem;
use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kernel::TraceId;
use rpc::margins::NoAnswer;
use serde::Serialize;

#[derive(Debug)]
pub struct Problem {
    status: StatusCode,
    code: &'static str,
    message: String,
    field: Option<&'static str>,
}

/// What the browser gets.
#[derive(Serialize)]
pub struct ProblemBody {
    /// For the program of the screens. Never changes.
    pub code: &'static str,
    /// For the person.
    pub message: String,
    /// The field that was filled in wrongly, if it was one.
    pub field: Option<&'static str>,
    /// Finds the lines of the logs that belong to this request.
    pub trace: String,
}

impl Problem {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self { status, code, message: message.into(), field: None }
    }

    pub fn not_signed_in() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "not_signed_in", "You are not signed in, or your session has ended.")
    }

    pub fn no_right() -> Self {
        Self::new(StatusCode::FORBIDDEN, "not_allowed", "Your role does not allow this.")
    }

    pub fn other_site() -> Self {
        Self::new(StatusCode::FORBIDDEN, "other_site", "This request did not come from a page of this server.")
    }

    pub fn not_there(what: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_there", format!("{what} does not exist."))
    }

    pub fn unusable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "unusable", message)
    }

    /// One field of a form is filled in wrongly.
    pub fn unusable_field(field: &'static str, message: impl Into<String>) -> Self {
        Self { field: Some(field), ..Self::unusable(message) }
    }

    pub fn changed_meanwhile() -> Self {
        access::Problem::ChangedMeanwhile.into()
    }

    /// Something that must not happen. The reason goes to the log and not to the browser.
    pub fn fault(reason: impl std::fmt::Display) -> Self {
        tracing::error!(event = "request.failed", "{reason}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "fault", "Something went wrong on the server.")
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let Self { status, code, message, field } = self;
        (status, Json(ProblemBody { code, message, field, trace: TraceId::current().to_string() })).into_response()
    }
}

impl From<sqlx::Error> for Problem {
    fn from(problem: sqlx::Error) -> Self {
        match problem {
            sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => {
                tracing::warn!(event = "request.without_database", "{problem}");
                let message = "This is not possible now, because the database does not answer. Try again in a moment.";
                Self::new(StatusCode::SERVICE_UNAVAILABLE, "no_database", message)
            }
            other => Self::fault(other),
        }
    }
}

/// Core has no answer, or cannot be asked.
impl From<NoAnswer> for Problem {
    fn from(problem: NoAnswer) -> Self {
        match problem {
            // asking the same again would give the same
            NoAnswer::Refused(reason) => Self::new(StatusCode::CONFLICT, "refused", sentence(&reason)),
            NoAnswer::Away(reason) => {
                tracing::warn!(event = "request.without_core", "core {reason}");
                let message =
                    "This is not possible now, because the calculation does not answer. Try again in a moment.";
                Self::new(StatusCode::SERVICE_UNAVAILABLE, "no_core", message)
            }
        }
    }
}

impl From<access::Problem> for Problem {
    fn from(problem: access::Problem) -> Self {
        let message = problem.to_string();
        match problem {
            access::Problem::Refused(refused) => {
                Self { field: Some(refused.field), ..Self::new(StatusCode::BAD_REQUEST, "unusable", message) }
            }
            access::Problem::NotAllowed(_) => Self::new(StatusCode::FORBIDDEN, "not_allowed", message),
            access::Problem::NotThere(_) => Self::new(StatusCode::NOT_FOUND, "not_there", message),
            access::Problem::ChangedMeanwhile => Self::new(StatusCode::CONFLICT, "changed_meanwhile", message),
            access::Problem::Database(problem) => problem.into(),
            access::Problem::Hash(problem) => Self::fault(problem),
        }
    }
}

impl From<reference::Fault> for Problem {
    fn from(fault: reference::Fault) -> Self {
        Self::unusable_field(fault.field, sentence(&fault.reason))
    }
}

impl From<reference::StoreError> for Problem {
    fn from(problem: reference::StoreError) -> Self {
        match problem {
            reference::StoreError::Clients(problems) => {
                Self::unusable(problems.iter().map(|p| sentence(p)).collect::<Vec<_>>().join(" "))
            }
            reference::StoreError::Database(problem) => problem.into(),
            problem @ reference::StoreError::LaterDayLoaded(_) => Self::unusable(sentence(&problem.to_string())),
        }
    }
}

/// Reasons begin small, because the commands put them behind a name. On a page each one stands alone.
pub fn sentence(reason: &str) -> String {
    let mut letters = reason.chars();
    letters.next().map(|first| format!("{}{}.", first.to_uppercase(), letters.as_str())).unwrap_or_default()
}

impl From<SignInProblem> for Problem {
    fn from(problem: SignInProblem) -> Self {
        let message = problem.to_string();
        match problem {
            SignInProblem::Wrong => Self::new(StatusCode::UNAUTHORIZED, "wrong_password", message),
            SignInProblem::TooMany => Self::new(StatusCode::TOO_MANY_REQUESTS, "too_many_tries", message),
            SignInProblem::Locked { .. } => Self::new(StatusCode::FORBIDDEN, "user_locked", message),
            SignInProblem::Disabled => Self::new(StatusCode::FORBIDDEN, "user_disabled", message),
            SignInProblem::Database(problem) => problem.into(),
            SignInProblem::Random(problem) => Self::fault(problem),
        }
    }
}

/// The screens never send these, unless they are of another version than the server.
macro_rules! unusable {
    ($($rejection:ty),*) => {$(
        impl From<$rejection> for Problem {
            fn from(rejection: $rejection) -> Self {
                // the text of the rejection repeats what was sent, which can be a password
                let (what, status) = (stringify!($rejection), rejection.status().as_u16());
                tracing::warn!(event = "request.unusable", what, status, "a request has the wrong form");
                Self::unusable("The server does not understand this request. Load the page again, then repeat it.")
            }
        }
    )*};
}
unusable!(JsonRejection, PathRejection, QueryRejection);
