//! Live figures on their way from core to the browsers. One stream from core feeds every open page.

mod book;
mod page;
pub mod socket;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::extract::ws;
use flate2::Compression;
use flate2::write::DeflateEncoder;
use rpc::live::{Alerts, Bans, IndexOptions, Update};
use serde::Serialize;
use tokio::sync::{OnceCell, broadcast};
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};

use self::book::Book;
pub use self::page::sees_alert;

/// Core says something every five seconds.
const SILENT: Duration = Duration::from_secs(20);
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// A page that is further behind gets everything again.
const MAY_BE_BEHIND: usize = 16;
/// In bytes. Packing a shorter message saves nothing that anybody would notice.
const PACKED_FROM: usize = 16 * 1024;

/// What a browser is told. The screens know the names in it.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Book(Box<Update>),
    Alerts(Alerts),
    /// The figures stand still for this reason. `None` when they move again.
    Problem {
        message: Option<String>,
    },
    /// So that a page notices a connection that is dead.
    Alive,
    /// The session has ended.
    SignedOut,
}

impl Message {
    /// As it goes to a page: a text, or a packed one when it is long. All positions of a large broker are nine megabytes, and
    /// twenty pages that get them every second would fill the network of an office.
    fn written(&self) -> ws::Message {
        let text = serde_json::to_string(self).expect("figures and words can always be written");
        if text.len() < PACKED_FROM {
            return ws::Message::Text(text.into());
        }
        // on the news of 50,000 positions a level less leaves a third more to send, and higher ones take longer for little
        let mut packed = DeflateEncoder::new(Vec::with_capacity(text.len() / 3), Compression::new(3));
        packed.write_all(text.as_bytes()).expect("memory takes everything");
        ws::Message::Binary(packed.finish().expect("memory takes everything").into())
    }
}

/// Away from the threads that serve everybody else, because a long message takes a tenth of a second.
async fn write(message: Arc<Message>) -> ws::Message {
    spawn_blocking(move || message.written()).await.expect("writing a message does not fail")
}

/// A message to every page, written only once.
struct News {
    message: Arc<Message>,
    written: OnceCell<ws::Message>,
}

impl News {
    async fn written(&self) -> ws::Message {
        self.written.get_or_init(|| write(self.message.clone())).await.clone()
    }
}

pub struct Live {
    known: Mutex<Known>,
    news: broadcast::Sender<Arc<News>>,
}

#[derive(Default)]
struct Known {
    /// `None` until core has answered for the first time.
    book: Option<Book>,
    problem: Option<String>,
}

impl Default for Live {
    fn default() -> Self {
        Self { known: Mutex::default(), news: broadcast::channel(MAY_BE_BEHIND).0 }
    }
}

impl Live {
    /// Every change is put in and told under the same lock, so whoever looks and listens under it misses nothing.
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// As core said it last. Nothing is known before that.
    pub fn bans(&self) -> Bans {
        self.known().book.as_ref().map(|book| book.bans().clone()).unwrap_or_default()
    }

    /// The same.
    pub fn index_options(&self) -> IndexOptions {
        self.known().book.as_ref().map(|book| book.index_options().clone()).unwrap_or_default()
    }

    fn tell(&self, message: Message) {
        // nobody listens while no page is open
        let _ = self.news.send(Arc::new(News { message: Arc::new(message), written: OnceCell::new() }));
    }

    pub(crate) fn take(&self, mut update: Update) {
        let mut known = self.known();
        known.book.get_or_insert_default().take(&update);
        if known.problem.take().is_some() {
            self.tell(Message::Problem { message: None });
        }
        let alerts = update.alerts.take();
        self.tell(Message::Book(Box::new(update)));
        if let Some(alerts) = alerts {
            self.tell(Message::Alerts(alerts));
        }
    }

    fn fail(&self, problem: String) {
        let mut known = self.known();
        if known.problem.as_ref() != Some(&problem) {
            tracing::warn!(event = "live.interrupted", "no live figures: {problem}");
            self.tell(Message::Problem { message: Some(problem.clone()) });
            known.problem = Some(problem);
        }
    }

    /// Listens to core for as long as the program runs.
    pub async fn follow(self: Arc<Self>, core: rpc::Connection) {
        loop {
            let problem = self.listen(core.clone()).await;
            self.fail(format!("The calculation program {problem}"));
            sleep(AGAIN_AFTER).await;
        }
    }

    /// Returns why it had to stop.
    async fn listen(&self, core: rpc::Connection) -> String {
        let mut updates = match rpc::live::watch(core).await {
            Ok(updates) => updates,
            Err(problem) => return problem,
        };
        loop {
            match timeout(SILENT, updates.next()).await {
                Ok(Ok(Some(update))) => self.take(update),
                Ok(Ok(None)) => return "has stopped".into(),
                Ok(Err(problem)) => return problem,
                Err(_) => return "says nothing".into(),
            }
        }
    }
}
