//! The connection that an open page keeps for live figures and alerts.

use std::sync::Arc;
use std::time::Duration;

use access::Token;
use axum::extract::State;
use axum::extract::ws::{self, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use jiff::Timestamp;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{MissedTickBehavior, interval, timeout};

use super::page::{Page, Told, Wants};
use super::{Message, News, write};
use crate::Shared;
use crate::guard::Asker;

/// An open page counts as use of the session, and a session that has ended closes the page.
const ASK_WHO_EVERY: Duration = Duration::from_secs(60);
const ALIVE_EVERY: Duration = Duration::from_secs(5);
/// Whoever cannot take a message in this time has gone, or gets everything after connecting again.
const TAKES_WITHIN: Duration = Duration::from_secs(30);
/// A page only says what it wants.
const LONGEST_WISH: usize = 1024;

pub async fn open(State(web): State<Arc<Shared>>, asker: Asker, upgrade: WebSocketUpgrade) -> Response {
    upgrade.max_message_size(LONGEST_WISH).on_upgrade(move |socket| async move {
        let mut connection = Connection { news: web.live.news.subscribe(), page: Page::new(asker.person), web, socket };
        // it ends when the page is closed or cannot be reached, and both are nothing to tell anybody
        let _ = connection.serve(&asker.token).await;
    })
}

struct Connection {
    web: Arc<Shared>,
    socket: WebSocket,
    page: Page,
    news: Receiver<Arc<News>>,
}

/// The connection is over.
struct Over;

impl Connection {
    async fn serve(&mut self, token: &Token) -> Result<(), Over> {
        // before anybody asks who it is: a change in between is then heard
        let mut changes = self.web.access.changes();
        let mut ask_who = interval(ASK_WHO_EVERY);
        let mut alive = interval(ALIVE_EVERY);
        alive.set_missed_tick_behavior(MissedTickBehavior::Delay);
        self.start_again().await?;
        loop {
            tokio::select! {
                said = self.socket.recv() => match said {
                    Some(Ok(ws::Message::Text(text))) => self.want(&text).await?,
                    Some(Ok(ws::Message::Close(_)) | Err(_)) | None => return Err(Over),
                    Some(Ok(_)) => {}
                },
                news = self.news.recv() => match news {
                    Ok(news) => match self.page.read(&news, &self.web.live) {
                        Told::Nothing => {}
                        Told::Everything => self.send(news.written().await).await?,
                        Told::Part(message) => self.send(write(Arc::new(message)).await).await?,
                    },
                    Err(RecvError::Lagged(_)) => self.start_again().await?,
                    Err(RecvError::Closed) => return Err(Over),
                },
                changed = changes.recv() => {
                    // whoever missed some cannot know that it was not this user
                    if changed.is_err() || changed.is_ok_and(|user| user == self.page.person.id) {
                        self.ask_who(token).await?;
                    }
                }
                _ = ask_who.tick() => self.ask_who(token).await?,
                _ = alive.tick() => self.send(Message::Alive.written()).await?,
            }
        }
    }

    async fn send(&mut self, message: ws::Message) -> Result<(), Over> {
        match timeout(TAKES_WITHIN, self.socket.send(message)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Over),
        }
    }

    /// Tells everything, and from then on what changes.
    async fn start_again(&mut self) -> Result<(), Over> {
        let messages = {
            let known = self.web.live.known();
            self.news = self.web.live.news.subscribe();
            self.page.whole(&known)
        };
        for message in messages {
            self.send(write(Arc::new(message)).await).await?;
        }
        Ok(())
    }

    async fn want(&mut self, text: &str) -> Result<(), Over> {
        let Ok(wants) = serde_json::from_str::<Wants>(text) else { return Err(Over) };
        if self.page.want(wants) { self.start_again().await } else { Ok(()) }
    }

    async fn ask_who(&mut self, token: &Token) -> Result<(), Over> {
        match self.web.access.who(token, Timestamp::now()).await {
            Ok(Some(person)) if person == self.page.person => Ok(()),
            // other rights or other clients
            Ok(Some(person)) => {
                self.page.person = person;
                self.start_again().await
            }
            Ok(None) => {
                self.send(Message::SignedOut.written()).await?;
                Err(Over)
            }
            Err(_) => Err(Over),
        }
    }
}

#[cfg(test)]
mod tests;
