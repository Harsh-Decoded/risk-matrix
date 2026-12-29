//! The files of the screens. Every address that is no file gets the one page, which then shows the right screen.

use std::path::PathBuf;

use axum::Router;
use axum::extract::Request;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use tower_http::services::{ServeDir, ServeFile};

/// The names in this folder change with their content.
const NEVER_CHANGE: &str = "/assets/";

pub fn router(folder: PathBuf) -> Router {
    let page = folder.join("index.html");
    if !page.exists() {
        tracing::warn!(event = "screens.missing", folder = %folder.display(), "the screens are not built");
        return Router::new().fallback(async || (StatusCode::NOT_FOUND, "The screens are not built.").into_response());
    }
    let files = ServeDir::new(folder).precompressed_gzip().fallback(ServeFile::new(page).precompressed_gzip());
    Router::new().fallback_service(files).layer(from_fn(say_how_long_to_keep))
}

async fn say_how_long_to_keep(request: Request, next: Next) -> Response {
    let is_lasting = request.uri().path().starts_with(NEVER_CHANGE);
    let mut answer = next.run(request).await;
    // a missing file gets the page instead, and that must not be kept under the name of the file
    let is_page = answer.headers().get("content-type").is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"));
    let keep = if is_lasting && !is_page { "public, max-age=31536000, immutable" } else { "no-cache" };
    answer.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static(keep));
    answer
}
