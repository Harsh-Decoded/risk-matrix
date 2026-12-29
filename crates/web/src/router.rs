//! The list of requests. A request can only be added together with who may ask, and `guard` checks that before the
//! request is looked at.

use std::sync::Arc;

use access::Right;
use axum::Router;
use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::from_fn_with_state;
use axum::routing::{MethodFilter, on};

use crate::Shared;
use crate::guard::{Guard, guard};
use crate::problem::Problem;

/// Who may ask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Needs {
    /// Everybody, before signing in.
    Nothing,
    SignedIn,
    /// One of these is enough.
    One(&'static [Right]),
}

pub struct Requests {
    shared: Arc<Shared>,
    router: Router<Arc<Shared>>,
    /// For the test that tries each of them without a session and without the right.
    pub list: Vec<(Method, &'static str, Needs)>,
}

impl Requests {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self { shared, router: Router::new(), list: Vec::new() }
    }

    fn add<H, T>(mut self, method: Method, path: &'static str, needs: Needs, answer: H) -> Self
    where
        H: Handler<T, Arc<Shared>>,
        T: 'static,
    {
        let filter = MethodFilter::try_from(method.clone()).expect("one of the methods below");
        let guard = from_fn_with_state(Guard { shared: self.shared.clone(), needs }, guard);
        self.router = self.router.route(path, on(filter, answer).route_layer(guard));
        self.list.push((method, path, needs));
        self
    }

    pub fn get<H: Handler<T, Arc<Shared>>, T: 'static>(self, path: &'static str, needs: Needs, answer: H) -> Self {
        self.add(Method::GET, path, needs, answer)
    }

    pub fn post<H: Handler<T, Arc<Shared>>, T: 'static>(self, path: &'static str, needs: Needs, answer: H) -> Self {
        self.add(Method::POST, path, needs, answer)
    }

    pub fn put<H: Handler<T, Arc<Shared>>, T: 'static>(self, path: &'static str, needs: Needs, answer: H) -> Self {
        self.add(Method::PUT, path, needs, answer)
    }

    pub fn delete<H: Handler<T, Arc<Shared>>, T: 'static>(self, path: &'static str, needs: Needs, answer: H) -> Self {
        self.add(Method::DELETE, path, needs, answer)
    }

    pub fn into_router(self) -> Router {
        // without this, a wrong address below /api would get the page of the screens
        let router = self.router.route("/api/{*rest}", axum::routing::any(async || Problem::not_there("This request")));
        router.with_state(self.shared)
    }
}
