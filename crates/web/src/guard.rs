//! What is checked before a request is looked at: where it comes from, whose session it has, and whether that person
//! may ask.

use std::sync::Arc;

use access::{Doer, Person, Token};
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, COOKIE, HOST, ORIGIN, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY, UPGRADE,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use jiff::Timestamp;
use kernel::TraceId;

use crate::Shared;
use crate::listener::Peer;
use crate::problem::Problem;
use crate::router::Needs;

pub const COOKIE_NAME: &str = "session";

#[derive(Clone)]
pub struct Guard {
    pub shared: Arc<Shared>,
    pub needs: Needs,
}

/// Where a request comes from. Every request has one.
#[derive(Clone)]
pub struct Visitor(pub Doer);

/// Who asks. Only requests that need a session have one.
#[derive(Clone)]
pub struct Asker {
    pub person: Arc<Person>,
    pub token: Token,
    pub doer: Doer,
}

pub async fn guard(State(Guard { shared, needs }): State<Guard>, mut request: Request, next: Next) -> Response {
    match admit(&shared, needs, &mut request).await {
        Ok(()) => next.run(request).await,
        Err(problem) => problem.into_response(),
    }
}

async fn admit(shared: &Shared, needs: Needs, request: &mut Request) -> Result<(), Problem> {
    let headers = request.headers();
    let only_reads = matches!(*request.method(), Method::GET | Method::HEAD) && !headers.contains_key(UPGRADE);
    if !only_reads && !is_from_our_pages(headers, shared.is_https) {
        return Err(Problem::other_site());
    }
    let address = request.extensions().get::<ConnectInfo<Peer>>().map(|ConnectInfo(Peer(at))| at.ip().to_canonical());
    let doer = Doer { user: None, address, trace_id: Some(TraceId::current().to_string()) };
    if needs == Needs::Nothing {
        request.extensions_mut().insert(Visitor(doer));
        return Ok(());
    }
    let token = token(headers).ok_or_else(Problem::not_signed_in)?;
    let person = shared.access.who(&token, Timestamp::now()).await?.ok_or_else(Problem::not_signed_in)?;
    if let Needs::One(rights) = needs
        && !rights.iter().any(|right| person.may(*right))
    {
        return Err(Problem::no_right());
    }
    let doer = Doer { user: Some(person.name.clone()), ..doer };
    request.extensions_mut().insert(Visitor(doer.clone()));
    request.extensions_mut().insert(Asker { person, token, doer });
    Ok(())
}

/// A page of another site can make a browser send requests here, and the browser then says which site it was.
fn is_from_our_pages(headers: &HeaderMap, is_https: bool) -> bool {
    let text = |name| headers.get(name).and_then(|value: &HeaderValue| value.to_str().ok());
    let (Some(origin), Some(host)) = (text(ORIGIN), text(HOST)) else { return false };
    let scheme = if is_https { "https://" } else { "http://" };
    origin.strip_prefix(scheme).is_some_and(|site| site.eq_ignore_ascii_case(host))
}

fn token(headers: &HeaderMap) -> Option<Token> {
    let cookies = headers.get_all(COOKIE).iter().filter_map(|value| value.to_str().ok());
    let mut values = cookies
        .flat_map(|line| line.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .filter_map(|(name, value)| (name == COOKIE_NAME).then(|| Token::read(value)).flatten());
    values.next()
}

/// The cookie for a session, or the one that removes it.
pub fn cookie(token: Option<&Token>, is_https: bool) -> HeaderValue {
    let (value, age) = match token {
        Some(token) => (token.reveal(), ""),
        None => (String::new(), "; Max-Age=0"),
    };
    let secure = if is_https { "; Secure" } else { "" };
    let text = format!("{COOKIE_NAME}={value}; Path=/; HttpOnly; SameSite=Strict{secure}{age}");
    let mut header = HeaderValue::try_from(text).expect("only plain letters");
    // keeps it out of logs that print headers
    header.set_sensitive(true);
    header
}

macro_rules! from_guard {
    ($what:ty) => {
        impl<S: Sync> FromRequestParts<S> for $what {
            type Rejection = Problem;

            async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Problem> {
                let missing = || Problem::fault("a request uses its asker without needing a session");
                parts.extensions.get().cloned().ok_or_else(missing)
            }
        }
    };
}
from_guard!(Visitor);
from_guard!(Asker);

/// Scripts come from this server only. The parts of the screens set styles on single elements, which counts as inline.
const CONTENT: HeaderValue = HeaderValue::from_static(
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
     font-src 'self' data:; connect-src 'self'; worker-src 'self' blob:; object-src 'none'; base-uri 'none'; \
     form-action 'self'; frame-ancestors 'none'",
);

/// Headers that keep browsers from doing what these pages never need.
pub async fn safe_headers(State(is_https): State<bool>, request: Request, next: Next) -> Response {
    let is_data = request.uri().path().starts_with("/api/");
    let mut answer = next.run(request).await;
    let headers = answer.headers_mut();
    headers.insert(CONTENT_SECURITY_POLICY, CONTENT);
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    if is_https {
        headers.insert(STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    if is_data {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    answer
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderName;

    use super::*;

    fn headers(pairs: &[(HeaderName, &str)]) -> HeaderMap {
        pairs.iter().map(|(name, value)| (name.clone(), HeaderValue::from_str(value).unwrap())).collect()
    }

    #[test]
    fn r3_changes_come_from_our_own_pages_only() {
        let ours = headers(&[(ORIGIN, "https://risk.test:8443"), (HOST, "risk.test:8443")]);
        assert!(is_from_our_pages(&ours, true) && !is_from_our_pages(&ours, false));
        for wrong in [
            headers(&[(ORIGIN, "https://other.test"), (HOST, "risk.test")]),
            headers(&[(ORIGIN, "https://risk.test.other.test"), (HOST, "risk.test")]),
            headers(&[(ORIGIN, "null"), (HOST, "risk.test")]),
            headers(&[(HOST, "risk.test")]),
        ] {
            assert!(!is_from_our_pages(&wrong, true), "{wrong:?}");
        }
    }

    #[test]
    fn s6_the_cookie_is_out_of_reach_for_scripts_and_other_sites() {
        let number = Token::random().unwrap();
        let text = String::from_utf8(cookie(Some(&number), true).as_bytes().to_vec()).unwrap();
        for part in ["HttpOnly", "SameSite=Strict", "Secure", "Path=/"] {
            assert!(text.contains(part), "{text}");
        }
        assert!(!cookie(Some(&number), false).to_str().unwrap().contains("Secure"));
        let sent = headers(&[(COOKIE, &format!("theme=dark; session={}", number.reveal()))]);
        assert_eq!(token(&sent), Some(number));
        assert_eq!(token(&headers(&[(COOKIE, "session=1; other")])), None);
    }
}
