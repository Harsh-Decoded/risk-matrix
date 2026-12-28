//! Hands the trace number from the program that asks to the one that answers, in the header `traceparent` of the W3C.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use kernel::TraceId;
use kernel::trace::within;
use tonic::codegen::http::{HeaderMap, HeaderValue, Request};
use tower::{Layer, Service};

const HEADER: &str = "traceparent";

/// Around everything that answers: the work gets the number that came with the question, or a new one.
#[derive(Debug, Clone, Copy)]
pub struct Traced;

#[derive(Debug, Clone)]
pub struct Answering<S>(S);

/// Around everything that asks: the question carries the current number.
#[derive(Debug, Clone)]
pub struct Asking<S>(pub(crate) S);

impl<S> Layer<S> for Traced {
    type Service = Answering<S>;

    fn layer(&self, inner: S) -> Answering<S> {
        Answering(inner)
    }
}

impl<S, B> Service<Request<B>> for Answering<S>
where
    S: Service<Request<B>, Future: Send + 'static>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        let id = received(request.headers()).unwrap_or_else(TraceId::new);
        let path = request.uri().path().to_string();
        let answer = self.0.call(request);
        Box::pin(within(id, async move {
            let start = Instant::now();
            let out = answer.await;
            let duration_ms = start.elapsed().as_millis() as u64;
            tracing::debug!(event = "request.answered", path, duration_ms, ok = out.is_ok(), "answered a request");
            out
        }))
    }
}

impl<S, B> Service<Request<B>> for Asking<S>
where
    S: Service<Request<B>>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, mut request: Request<B>) -> Self::Future {
        // The third part names the step within the request. None is recorded, so it only has to be there.
        let value = format!("00-{}-0000000000000001-01", TraceId::current());
        if let Ok(value) = HeaderValue::from_str(&value) {
            request.headers_mut().insert(HEADER, value);
        }
        self.0.call(request)
    }
}

fn received(headers: &HeaderMap) -> Option<TraceId> {
    headers.get(HEADER)?.to_str().ok()?.split('-').nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use tower::{ServiceExt, service_fn};

    use super::*;

    #[tokio::test]
    async fn the_one_who_answers_works_under_the_number_of_the_one_who_asks() {
        let tell = || service_fn(async |_: Request<()>| Ok::<_, Infallible>(TraceId::current()));
        let id = TraceId::new();
        let answer = within(id, Asking(Traced.layer(tell())).oneshot(Request::new(()))).await;
        assert_eq!(answer, Ok(id));
        let without_header = Traced.layer(tell()).oneshot(Request::new(())).await.unwrap();
        assert!(without_header != id && without_header != TraceId::current(), "it starts a number of its own");
    }

    #[test]
    fn a_damaged_header_is_no_number() {
        for text in ["", "00", "00-xyz-1-01"] {
            let headers = HeaderMap::from_iter([(HEADER.parse().unwrap(), HeaderValue::from_static(text))]);
            assert_eq!(received(&headers), None);
        }
    }
}
