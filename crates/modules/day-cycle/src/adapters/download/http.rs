//! One request to a web server, and what comes back.

use std::path::Path;
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{ACCEPT, AUTHORIZATION, CONNECTION, CONTENT_TYPE, HOST, LOCATION, USER_AGENT};
use hyper::{Method, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{Fault, Secured};

/// Says that a program asks, and nothing about who runs it.
const WHO_ASKS: &str = "Mozilla/5.0 (compatible; day-files/1.0)";
const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// Between two parts of a file.
const SILENCE: Duration = Duration::from_secs(60);
const MOST_REDIRECTS: usize = 5;

pub struct Request<'a> {
    pub url: &'a str,
    /// What a member's site gave at the sign-in.
    pub token: Option<&'a str>,
    /// Sent instead of only asking.
    pub json: Option<String>,
    /// So long the server may think before it begins to answer.
    pub answer_within: Duration,
}

impl<'a> Request<'a> {
    pub fn get(url: &'a str) -> Self {
        Self { url, token: None, json: None, answer_within: ANSWER_WITHIN }
    }
}

pub type Answer = hyper::Response<Incoming>;

/// Asks, and follows to another address when the server says so.
pub async fn ask(secured: &Secured, request: Request<'_>) -> Result<Answer, Fault> {
    let mut url: Uri = request.url.parse().map_err(|e| Fault::broken(request.url, e))?;
    for _ in 0..=MOST_REDIRECTS {
        let host = url.host().unwrap_or_default().to_string();
        let answer = once(secured, &url, &request).await?;
        if !answer.status().is_redirection() {
            return Ok(answer);
        }
        let to = answer.headers().get(LOCATION).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let next = redirected(&url, to)
            .ok_or_else(|| Fault::broken(&host, "it sends us to an address that makes no sense"))?;
        // the token is for this server only, and what was secured stays so
        if request.token.is_some() || request.json.is_some() || next.scheme_str() != Some("https") {
            return Err(Fault::broken(&host, "it sends us to another address"));
        }
        url = next;
    }
    Err(Fault::broken(request.url, "it sends us from one address to the next"))
}

/// Asks on a connection that is open already, and follows nowhere.
pub async fn ask_on(stream: TcpStream, url: &Uri) -> Result<Answer, Fault> {
    exchange(stream, url, &Request::get("")).await
}

fn redirected(from: &Uri, to: &str) -> Option<Uri> {
    if to.starts_with('/') && !to.starts_with("//") {
        return format!("{}://{}{to}", from.scheme_str()?, from.authority()?).parse().ok();
    }
    to.parse().ok().filter(|uri: &Uri| uri.scheme().is_some() && uri.host().is_some())
}

async fn once(secured: &Secured, url: &Uri, request: &Request<'_>) -> Result<Answer, Fault> {
    let host = url.host().ok_or_else(|| Fault::broken(request.url, "this is no address"))?;
    if url.scheme_str() != Some("https") {
        return Err(Fault::broken(request.url, "this is no address of a secured web server"));
    }
    exchange(secured.connect(host, url.port_u16().unwrap_or(443)).await?, url, request).await
}

async fn exchange<S>(stream: S, url: &Uri, request: &Request<'_>) -> Result<Answer, Fault>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let host = url.host().unwrap_or_default();
    let mut send = hyper::Request::builder()
        .method(if request.json.is_some() { Method::POST } else { Method::GET })
        .uri(url.path_and_query().map_or("/", |p| p.as_str()))
        .header(HOST, url.authority().map_or(host, |a| a.as_str()))
        .header(USER_AGENT, WHO_ASKS)
        .header(ACCEPT, "*/*")
        .header(CONNECTION, "close");
    if let Some(token) = request.token {
        send = send.header(AUTHORIZATION, format!("Bearer {token}"));
    }
    if request.json.is_some() {
        send = send.header(CONTENT_TYPE, "application/json");
    }
    let body = Full::new(Bytes::from(request.json.clone().unwrap_or_default()));
    let send = send.body(body).map_err(|_| Fault::broken(host, "the request cannot be written"))?;

    let asking = async {
        let (mut sender, connection) = hyper::client::conn::http1::Builder::new()
            // NSE's site for members breaks one header over two lines
            .allow_obsolete_multiline_headers_in_responses(true)
            .handshake(TokioIo::new(stream))
            .await?;
        // ends by itself when the answer has been read or dropped
        tokio::spawn(connection);
        sender.send_request(send).await
    };
    match tokio::time::timeout(request.answer_within, asking).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(e)) => Err(Fault::broken(host, format!("no answer: {}", with_cause(&e)))),
        Err(_) => Err(Fault::broken(host, "no answer")),
    }
}

/// Hyper names the cause only on request.
fn with_cause(e: &hyper::Error) -> String {
    match std::error::Error::source(e) {
        Some(cause) => format!("{e}: {cause}"),
        None => e.to_string(),
    }
}

/// Whether the answer is a page for people, such as "not found" or "are you a person".
pub fn is_page(answer: &Answer) -> bool {
    let kind = answer.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    kind.trim_start().to_ascii_lowercase().starts_with("text/html")
}

async fn next(answer: &mut Answer) -> Result<Option<Bytes>, Fault> {
    loop {
        let frame = match tokio::time::timeout(SILENCE, answer.body_mut().frame()).await {
            Ok(Some(Ok(frame))) => frame,
            Ok(Some(Err(e))) => return Err(Fault::Broken(format!("it broke off: {}", with_cause(&e)))),
            Ok(None) => return Ok(None),
            Err(_) => return Err(Fault::Broken("it broke off: nothing came for a minute".into())),
        };
        if let Ok(data) = frame.into_data() {
            return Ok(Some(data));
        }
    }
}

/// A short answer. An error status makes no difference here: its text can say why.
pub async fn read(mut answer: Answer, largest: u64) -> Result<Vec<u8>, Fault> {
    let mut out = Vec::new();
    while let Some(part) = next(&mut answer).await? {
        out.extend_from_slice(&part);
        if out.len() as u64 > largest {
            return Err(Fault::Broken("the answer is far too long".into()));
        }
    }
    Ok(out)
}

/// Writes a file as it comes.
pub async fn save(mut answer: Answer, to: &Path, largest: u64) -> Result<(), Fault> {
    let writing = |e: std::io::Error| Fault::broken("it cannot be written", e);
    let mut file = tokio::fs::File::create(to).await.map_err(writing)?;
    let mut size = 0;
    while let Some(part) = next(&mut answer).await? {
        size += part.len() as u64;
        if size > largest {
            return Err(Fault::Broken("it is far too large".into()));
        }
        file.write_all(&part).await.map_err(writing)?;
    }
    file.flush().await.map_err(writing)
}

/// What the status of an answer that has no file means.
pub fn no_file(status: StatusCode) -> Fault {
    match status.as_u16() {
        // some sites say "forbidden" for a file that does not exist
        403 | 404 | 410 => Fault::NotThere(format!("the site does not give it ({})", status.as_u16())),
        code => Fault::Broken(format!("the site says {code}")),
    }
}
