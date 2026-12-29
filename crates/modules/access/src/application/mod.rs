mod saved;
mod sign_in;
mod users;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use jiff::{SignedDuration, Timestamp};
use sqlx::PgPool;
use tokio::sync::{Semaphore, broadcast};

pub use sign_in::SignInProblem;
pub use users::NewUser;

use crate::adapters::secrets::{HashProblem, Token, TokenHash, hash_password, is_right};
use crate::adapters::sessions;
use crate::domain::attempts::Tries;
use crate::domain::rules::Refused;
use crate::domain::session;
use crate::domain::user::Person;

/// How long an answer of the database about a session counts. A change made by this program counts at once.
const ASK_AGAIN: SignedDuration = SignedDuration::from_secs(5);
/// How long it counts while the database is away, so that live figures go on.
const WITHOUT_DATABASE: SignedDuration = SignedDuration::from_mins(5);
/// Use is written down this often at most.
const NOTE_USE: SignedDuration = SignedDuration::from_mins(1);
/// Each check of a password takes 19 MiB and a processor.
const PASSWORDS_AT_ONCE: usize = 4;

/// Users, their sessions and what they saved. One for the whole program.
pub struct Access {
    db: PgPool,
    known: Mutex<HashMap<TokenHash, Known>>,
    tries: Mutex<Tries>,
    hashing: Semaphore,
    changed: broadcast::Sender<i32>,
}

struct Known {
    person: Arc<Person>,
    used_at: Timestamp,
    last_end: Timestamp,
    asked_at: Timestamp,
}

impl Known {
    fn is_over(&self, now: Timestamp) -> bool {
        now >= session::ends(self.used_at, self.last_end)
    }
}

/// Why a change was not made.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error(transparent)]
    Refused(#[from] Refused),
    #[error("{0}")]
    NotAllowed(&'static str),
    #[error("{0} does not exist any more.")]
    NotThere(&'static str),
    #[error("Somebody else changed this in the meantime. Look at it again, then repeat your change.")]
    ChangedMeanwhile,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Hash(#[from] HashProblem),
}

impl Access {
    pub fn new(db: PgPool) -> Self {
        Self {
            db,
            known: Mutex::default(),
            tries: Mutex::default(),
            hashing: Semaphore::new(PASSWORDS_AT_ONCE),
            changed: broadcast::channel(64).0,
        }
    }

    /// Whose session this is, or `None` if it ended. Asking counts as use.
    pub async fn who(&self, token: &Token, now: Timestamp) -> Result<Option<Arc<Person>>, sqlx::Error> {
        let hash = token.hash();
        if let Some(person) = self.remembered(&hash, now, ASK_AGAIN) {
            return Ok(Some(person));
        }
        match self.ask(&hash, now).await {
            Err(problem) => self.remembered(&hash, now, WITHOUT_DATABASE).map(Some).ok_or(problem),
            answer => answer,
        }
    }

    fn remembered(&self, hash: &TokenHash, now: Timestamp, at_most: SignedDuration) -> Option<Arc<Person>> {
        let known = self.known();
        let entry = known.get(hash)?;
        let is_fresh = now.duration_since(entry.asked_at) < at_most;
        (is_fresh && !entry.is_over(now)).then(|| entry.person.clone())
    }

    async fn ask(&self, hash: &TokenHash, now: Timestamp) -> Result<Option<Arc<Person>>, sqlx::Error> {
        let mut db = self.db.acquire().await?;
        let found = sessions::find(&mut db, hash).await?;
        let known = found.map(|session| Known {
            person: Arc::new(session.person),
            used_at: session.used_at,
            last_end: session.last_end,
            asked_at: now,
        });
        let Some(mut known) = known.filter(|known| !known.is_over(now)) else {
            self.known().remove(hash);
            return Ok(None);
        };
        if now.duration_since(known.used_at) >= NOTE_USE {
            sessions::note_use(&mut db, hash, now).await?;
            known.used_at = now;
        }
        let person = known.person.clone();
        let mut all = self.known();
        all.retain(|_, known| !known.is_over(now));
        all.insert(*hash, known);
        Ok(Some(person))
    }

    /// The numbers of users whose rights, clients or sessions changed. Who keeps a connection open for one of them has
    /// to ask `who` again.
    pub fn changes(&self) -> broadcast::Receiver<i32> {
        self.changed.subscribe()
    }

    fn tell_changed(&self, user: i32) {
        self.known().retain(|_, known| known.person.id != user);
        // nobody listens while no page is open
        let _ = self.changed.send(user);
    }

    /// The lock is only held for a look, so a panic in between cannot leave half an entry.
    fn known(&self) -> std::sync::MutexGuard<'_, HashMap<TokenHash, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Away from the threads that answer requests, and only a few at once.
    async fn hash(&self, password: String) -> Result<String, HashProblem> {
        let _turn = self.hashing.acquire().await;
        tokio::task::spawn_blocking(move || hash_password(&password)).await.expect("hashing does not panic")
    }

    async fn check(&self, password: String, hash: Option<String>) -> bool {
        let _turn = self.hashing.acquire().await;
        tokio::task::spawn_blocking(move || is_right(&password, hash.as_deref())).await.unwrap_or(false)
    }
}
